//! 按消息类型分派：会话开关、按键、轮询、失焦上屏、选区 / 光标矩形 / 中英模式的通知。

use fengling_platform::protocol::{
    CandidateHit, ClientMessage, Frame, KeyEvent, KeyOutcome, PROTOCOL_VERSION,
    SESSION_OPENED_SINCE, ServerMessage, SessionId,
};

use std::time::Instant;

use fengling_platform::logs::SLOW_MESSAGE;

use super::Router;
use super::key::{ESCAPE, Effect};
use super::session::SessionInfo;

impl Router {
    pub(super) fn dispatch(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        match message {
            ClientMessage::OpenSession {
                session,
                app,
                protocol,
            } => {
                tracing::debug!(?session, app, protocol, "会话打开");
                if protocol != PROTOCOL_VERSION {
                    tracing::warn!(
                        ?session,
                        app,
                        dll = protocol,
                        server = PROTOCOL_VERSION,
                        "DLL 与 Server 的协议版本不同（应用还没重启、用着旧 DLL？），照常服务"
                    );
                }
                // 同一会话重开（DLL 断线重连）：从干净状态起。
                if self.focused == Some(session) {
                    self.reset_composition();
                    self.focused = None;
                }
                self.sessions.insert(
                    session,
                    SessionInfo {
                        app,
                        private: false,
                        inline_suppressed: false,
                        english: None,
                        protocol,
                    },
                );
                // 按键行为设置回一次，让 DLL 不必自己读配置文件。**只回给会读这条回包的 DLL**：
                // 更老的 DLL 的 `open` 是只写不读，多回一条会被它当成下一次 `Poll` 的应答而报错，
                // 那条连接就废了（老 DLL 在没重启的应用里还会活很久）。它们从 `ModeSync` 那一拍
                // 也能拿到同一份（新字段它直接忽略），只是慢一拍。
                (protocol >= SESSION_OPENED_SINCE).then(|| ServerMessage::SessionOpened {
                    session,
                    input: self.input_settings(session),
                })
            }
            ClientMessage::Key { session, event } => {
                self.note_ime_activity();
                Some(self.handle_key(session, event))
            }
            ClientMessage::Poll { session } => {
                self.note_ime_activity();
                Some(self.handle_poll(session))
            }
            ClientMessage::Commit { session } => {
                let text = self.commit_raw_for(session);
                tracing::debug!(?session, ?text, "焦点离开，结束组句");
                Some(ServerMessage::Committed { session, text })
            }
            ClientMessage::Surrounding { session, text } => {
                tracing::trace!(?session, chars = text.chars().count(), "收到光标前文");
                self.set_surrounding(session, text);
                None
            }
            ClientMessage::Privacy { session, private } => {
                tracing::debug!(?session, private, "输入框私密状态");
                self.set_privacy(session, private);
                None
            }
            ClientMessage::Selection { .. } => None,
            ClientMessage::PositionCandidates {
                session,
                rect,
                inline_suppressed,
            } => {
                self.position_candidates(session, rect, inline_suppressed);
                None
            }
            ClientMessage::CandidateHit { session, hit } => {
                // 系统界面宿主里那扇窗在 DLL 进程里，点它 Server 的候选窗口看不到：
                // 换成与自绘窗点击同一个目标，走同一条选词 / 翻页链路。
                tracing::debug!(?session, ?hit, "进程内候选窗点击");
                if self.focused == Some(session) {
                    self.handle_candidate_mouse(super::CandidateMouse::Click(hit_target(hit)));
                }
                None
            }
            ClientMessage::HideCandidates { session } => {
                // 组句在 DLL 侧结束（应用终止组句）：只收窗口；缓冲留给下一键的 Commit 清。
                if self.focused == Some(session) {
                    self.cancel_prediction();
                    self.hide_candidate_window();
                }
                None
            }
            ClientMessage::ModeChanged { session, english } => {
                tracing::debug!(?session, english, "输入模式");
                self.handle_mode_changed(session, english);
                None
            }
            ClientMessage::SyncMode { session } => {
                self.activate_mode(session);
                self.handle_ime_active();
                Some(ServerMessage::ModeSync {
                    session,
                    english: Some(self.english),
                    input: self.input_settings(session),
                    indicator: self.indicator_state(),
                })
            }
            ClientMessage::ImeSwitched { session } => {
                tracing::debug!(?session, "切成了别的输入法");
                self.handle_ime_switched();
                None
            }
            ClientMessage::Indicator { session, command } => {
                tracing::debug!(?session, ?command, "任务栏图标菜单");
                self.activate_mode(session);
                self.handle_indicator(command);
                None
            }
            ClientMessage::CloseSession { session } => {
                self.sessions.remove(&session);
                if self.mode_session == Some(session) {
                    self.mode_session = None;
                }
                if self.focused == Some(session) {
                    self.reset_composition();
                    self.focused = None;
                }
                self.flush_learning();
                tracing::debug!(?session, "会话关闭");
                None
            }
        }
    }

    fn handle_key(&mut self, session: SessionId, event: KeyEvent) -> ServerMessage {
        self.ensure_focus(session);
        self.pending_caret = None;
        self.notice = None;
        let menu_closed = self.candidates.close_menu();
        // 右键菜单弹着：Esc 只关菜单、不清输入；别的键关菜单后照常处理
        if menu_closed && event.virtual_key == ESCAPE {
            return ServerMessage::KeyResult {
                session,
                outcome: KeyOutcome::Consumed,
                commit: None,
                frame: self.current_frame(),
                english: None,
                caret: None,
            };
        }
        let started = Instant::now();
        let effect = self.apply_key(&event);
        let applied = started.elapsed();
        let (commit, outcome) = match effect {
            Effect::Changed(commit) => {
                self.recompose();
                self.offer_follow_ups(commit.as_deref());
                (commit, KeyOutcome::Consumed)
            }
            Effect::Navigated => (None, KeyOutcome::Consumed),
            Effect::Passthrough => (None, KeyOutcome::Passthrough),
        };
        // 点击上屏的字还没等到轮询就来了键：接在这次结果前面，免得丢
        let commit = match (self.take_clicked(session), commit) {
            (Some(clicked), commit) => Some(clicked + commit.as_deref().unwrap_or_default()),
            (None, commit) => commit,
        };
        // 选词没选完一段拼音时 Core 把词留在组句里、上屏文本是空串：不让 DLL 结束组句
        let commit = commit.filter(|text| !text.is_empty());
        let composed = started.elapsed();
        self.poll_prediction();
        self.engine.tick_panel_translation(Instant::now());
        let polled = started.elapsed();
        // 自绘窗吃未降级的帧；发给 DLL 的那份按老协议降级（见 composed 的 current_frame）
        let shown = self.self_drawn_frame();
        let framed = started.elapsed();
        self.reconcile_candidates(&shown);
        let drawn = started.elapsed();
        if drawn >= SLOW_MESSAGE {
            tracing::warn!(
                apply_ms = applied.as_millis() as u64,
                recompose_ms = (composed - applied).as_millis() as u64,
                poll_ms = (polled - composed).as_millis() as u64,
                frame_ms = (framed - polled).as_millis() as u64,
                draw_ms = (drawn - framed).as_millis() as u64,
                "slow key breakdown"
            );
        }
        ServerMessage::KeyResult {
            session,
            outcome,
            commit,
            frame: self.current_frame(),
            english: None,
            caret: self.pending_caret.take(),
        }
    }

    /// 云联想轮询：聚焦会话拉一次异步结果回最新一帧，否则回空帧。释义兜底与本地整句模型也借这个节拍收。
    fn handle_poll(&mut self, session: SessionId) -> ServerMessage {
        self.tick();
        let learned = self.engine.poll_glosses();
        if learned > 0 {
            tracing::info!(learned, "释义兜底写入个人释义表");
        }
        let frame = if self.focused == Some(session) {
            // 联想条静止显示中不会有云联想或面板翻译变化，直接回当前帧供 DLL 取鼠标点击即可
            if !self.follow_up_active() {
                self.poll_prediction();
                self.engine.tick_panel_translation(Instant::now());
                let shown = self.self_drawn_frame();
                self.reconcile_candidates(&shown);
            }
            self.current_frame()
        } else {
            Frame::default()
        };
        ServerMessage::Update {
            session,
            frame,
            commit: self.take_clicked(session),
        }
    }
}

/// 协议里的点击目标换成渲染器的目标：两边值一一对应，选中后走同一条 `handle_click`。
fn hit_target(hit: CandidateHit) -> fengling_render::HitTarget {
    match hit {
        CandidateHit::Candidate(offset) => fengling_render::HitTarget::Candidate(offset),
        CandidateHit::Translation { candidate, sense } => {
            fengling_render::HitTarget::Translation { candidate, sense }
        }
        CandidateHit::Page(step) => fengling_render::HitTarget::Page(step),
    }
}
