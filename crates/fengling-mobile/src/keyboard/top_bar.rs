//! 顶部自绘浮条（常用语 / 剪贴板编辑条）的生命周期、触摸分发与命令拦截。

use bamboo_slip::{TouchEvent, TouchPhase};
use fengling_learning::{DEFAULT_GROUP, PhraseBook};

use crate::gesture::TouchOutcome;
use crate::keyboard::MobileKeyboard;
use crate::session::{CursorDirection, EditAction, ShellCommand};
use crate::top_bar::phrase_editor::{EditorTarget, PhraseEditorState};
use crate::top_bar::{TopBar, TopBarAction, TopBarDrawMetrics};

impl MobileKeyboard {
    /// 当前顶部浮条占用的逻辑高度（点；未打开时为 0）。
    pub fn extra_top_height_pt(&self) -> f32 {
        self.top_bar.height_pt()
    }

    /// 当前是否打开了顶部自绘浮条（常用语 / 剪贴板编辑条）。
    pub fn has_top_bar(&self) -> bool {
        self.top_bar.is_open()
    }

    /// 当前顶部浮条只读引用（供测试检查状态）。
    pub fn top_bar(&self) -> &TopBar {
        &self.top_bar
    }

    /// 打开常用语新增 / 编辑浮条（关闭当前覆盖面板、停用统计、返回高度变化命令）。
    pub fn open_phrase_editor(
        &mut self,
        index: Option<usize>,
        fallback_group: &str,
    ) -> Vec<ShellCommand> {
        let mut commands = self.close_top_bar_inner(false);
        self.close_panel();
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.session.reset();
        self.candidates_dirty = true;

        let (initial_text, initial_group, initial_code, groups) =
            self.load_phrase_editor_seed(index, fallback_group);
        let state = PhraseEditorState::for_phrase(
            index,
            &initial_text,
            &initial_group,
            &initial_code,
            groups,
        );
        self.mount_top_bar(TopBar::PhraseEditor(state), &mut commands);
        commands
    }

    /// 打开剪贴板条目编辑浮条。
    pub fn open_clip_editor(&mut self, index: usize, initial_text: &str) -> Vec<ShellCommand> {
        let mut commands = self.close_top_bar_inner(false);
        self.close_panel();
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.session.reset();
        self.candidates_dirty = true;

        let state = PhraseEditorState::for_clip(index, initial_text);
        self.mount_top_bar(TopBar::PhraseEditor(state), &mut commands);
        commands
    }

    /// 关闭当前顶部浮条。
    pub fn close_top_bar(&mut self, _confirm: bool) -> Vec<ShellCommand> {
        self.close_top_bar_inner(false)
    }

    fn load_phrase_editor_seed(
        &self,
        index: Option<usize>,
        fallback_group: &str,
    ) -> (String, String, String, Vec<String>) {
        if let Some(dir) = self.session.user_dir() {
            let book = PhraseBook::open(dir);
            let mut groups = book.groups();
            if !groups.iter().any(|g| g == DEFAULT_GROUP) {
                groups.insert(0, DEFAULT_GROUP.to_owned());
            }
            if let Some(item) = index.and_then(|i| book.phrases().get(i)) {
                return (
                    item.text.clone(),
                    item.group.clone(),
                    item.code.clone(),
                    groups,
                );
            }
            let group = if fallback_group.trim().is_empty() {
                DEFAULT_GROUP.to_owned()
            } else {
                fallback_group.trim().to_owned()
            };
            return (String::new(), group, String::new(), groups);
        }
        let mut groups = self.clipboard_cache.groups.clone();
        if !groups.iter().any(|g| g == DEFAULT_GROUP) {
            groups.insert(0, DEFAULT_GROUP.to_owned());
        }
        let group = if fallback_group.trim().is_empty() {
            DEFAULT_GROUP.to_owned()
        } else {
            fallback_group.trim().to_owned()
        };
        (String::new(), group, String::new(), groups)
    }

    fn mount_top_bar(&mut self, next: TopBar, commands: &mut Vec<ShellCommand>) {
        let next_height = next.height_pt();
        let next_return = next
            .return_label_override()
            .map(str::to_owned)
            .unwrap_or_else(|| self.base_return_label.clone());
        self.top_bar = next;
        self.session.set_metered(false);
        self.layout_spec.top_bar_height_pt = next_height;
        self.layout_spec.return_label = next_return;
        self.rebuild_layout();
        commands.push(ShellCommand::TopBarHeightChanged(next_height.round() as u32));
    }

    pub(in crate::keyboard) fn close_top_bar_inner(&mut self, _confirm: bool) -> Vec<ShellCommand> {
        if !self.top_bar.is_open() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        let _prev = std::mem::take(&mut self.top_bar);
        self.set_code_input_mode(false);
        self.session.set_metered(true);
        self.session.reset();
        self.gesture.reset_candidate_scroll();
        self.candidates_dirty = true;
        self.layout_spec.top_bar_height_pt = 0.0;
        self.layout_spec.return_label = self.base_return_label.clone();
        self.rebuild_layout();
        commands.push(ShellCommand::TopBarHeightChanged(0));
        commands
    }

    /// 渲染后把顶栏计算出的滚动偏移写回状态。
    pub(in crate::keyboard) fn sync_top_bar_metrics(&mut self, metrics: TopBarDrawMetrics) {
        let TopBarDrawMetrics::PhraseScroll(scroll) = metrics;
        if let TopBar::PhraseEditor(s) = &mut self.top_bar {
            s.text_scroll_px = scroll;
        }
    }

    /// 尝试由顶部浮条消费触摸事件（命中顶栏区或已被顶栏捕获的指针）。
    pub(in crate::keyboard) fn handle_top_bar_touch(
        &mut self,
        event: TouchEvent,
    ) -> Option<TouchOutcome> {
        if !self.top_bar.is_open() {
            return None;
        }
        let captured = self.top_bar.captures_pointer(event.id);
        let in_bar = event.phase == TouchPhase::Down && self.layout.in_top_bar(event.y);
        if !captured && !in_bar {
            return None;
        }
        let (haptic, mut needs_render, actions) = self.top_bar.handle_touch(
            event,
            &self.layout,
            self.surface.painter_mut(),
            &self.palette,
        );
        let mut commands = Vec::new();
        for action in actions {
            let changed = self.apply_top_bar_action(action, &mut commands);
            needs_render |= changed;
        }
        if self.candidates_dirty {
            self.ensure_candidate_slots();
        }
        Some(TouchOutcome {
            haptic,
            haptic_hold: false,
            needs_render,
            commands,
            next_tick_ms: self.top_bar_next_tick_ms(event.time_ms),
        })
    }

    fn apply_top_bar_action(
        &mut self,
        action: TopBarAction,
        commands: &mut Vec<ShellCommand>,
    ) -> bool {
        match action {
            TopBarAction::CursorMoved => {
                if self.session.is_composing() {
                    self.session.reset();
                    self.gesture.reset_candidate_scroll();
                    self.candidates_dirty = true;
                    return true;
                }
                false
            }
            TopBarAction::SetCodeInputMode(enabled) => {
                self.session.reset();
                self.set_code_input_mode(enabled);
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            TopBarAction::CancelPhrase { is_phrase } => {
                commands.extend(self.close_top_bar_inner(false));
                self.open_clipboard_panel(is_phrase);
                true
            }
            TopBarAction::SavePhrase { .. } => {
                self.settle_composing_into_top_bar();
                let saved_info = match &self.top_bar {
                    TopBar::PhraseEditor(s) => match s.target {
                        EditorTarget::Phrase { index } => Some((
                            index,
                            s.text.as_str().to_owned(),
                            s.chosen_group(),
                            s.code.as_str().to_owned(),
                        )),
                        EditorTarget::Clip { .. } => None,
                    },
                    _ => None,
                };
                if let Some((index, text, group, code)) = saved_info
                    && !text.trim().is_empty()
                {
                    let _ = self.save_phrase_entry(index, &text, &group, &code);
                    let trimmed_group = group.trim();
                    self.last_phrase_group = if trimmed_group.is_empty() {
                        DEFAULT_GROUP.to_owned()
                    } else {
                        trimmed_group.to_owned()
                    };
                }
                commands.extend(self.close_top_bar_inner(false));
                self.open_clipboard_panel(true);
                true
            }
            TopBarAction::SaveClip { .. } => {
                self.settle_composing_into_top_bar();
                let saved_info = match &self.top_bar {
                    TopBar::PhraseEditor(s) => match s.target {
                        EditorTarget::Clip { index } => Some((index, s.text.as_str().to_owned())),
                        EditorTarget::Phrase { .. } => None,
                    },
                    _ => None,
                };
                if let Some((index, text)) = saved_info {
                    let _ = self.update_clip_entry(index, &text);
                    commands.push(ShellCommand::ClipboardChanged);
                }
                commands.extend(self.close_top_bar_inner(false));
                self.open_clipboard_panel(false);
                true
            }
        }
    }

    fn settle_composing_into_top_bar(&mut self) {
        if let Some(ShellCommand::CommitText(settled)) = self.session.settle()
            && let TopBar::PhraseEditor(s) = &mut self.top_bar
        {
            let _ = s.insert_text(&settled);
        }
    }

    pub(in crate::keyboard) fn tick_top_bar(&mut self, _now_ms: u64) -> Option<TouchOutcome> {
        None
    }

    pub(in crate::keyboard) fn top_bar_next_tick_ms(&self, _now_ms: u64) -> Option<u64> {
        None
    }

    /// 顶部浮条打开期间，把键盘/候选/面板产出的文本编辑命令全部截留在浮条内部，不碰外部输入框。
    pub(in crate::keyboard) fn intercept_top_bar_commands(
        &mut self,
        commands: &mut Vec<ShellCommand>,
        _now_ms: u64,
    ) -> bool {
        if !self.top_bar.is_open() || commands.is_empty() {
            return false;
        }
        let incoming = std::mem::take(commands);
        let mut out = Vec::with_capacity(incoming.len());
        let mut bar_changed = false;

        for cmd in incoming {
            if !self.top_bar.is_open() {
                out.push(cmd);
                continue;
            }
            match cmd {
                ShellCommand::CommitText(text) => {
                    if let TopBar::PhraseEditor(s) = &mut self.top_bar {
                        bar_changed |= s.insert_text(&text);
                    }
                }
                ShellCommand::CommitPair { text, back } => {
                    if let TopBar::PhraseEditor(s) = &mut self.top_bar {
                        bar_changed |= s.insert_pair(&text, back as usize);
                    }
                }
                ShellCommand::SkipCloser(closer) => {
                    if let TopBar::PhraseEditor(s) = &mut self.top_bar {
                        bar_changed |= s.skip_closer(&closer);
                    }
                }
                ShellCommand::DeletePair { open, close } => {
                    if let TopBar::PhraseEditor(s) = &mut self.top_bar {
                        bar_changed |= s.delete_pair(&open, &close);
                    }
                }
                ShellCommand::DeleteBackward(count) => {
                    if let TopBar::PhraseEditor(s) = &mut self.top_bar {
                        bar_changed |= s.delete_backward(count as usize);
                    }
                }
                ShellCommand::MoveCursor(delta) => {
                    if let TopBar::PhraseEditor(s) = &mut self.top_bar {
                        bar_changed |= s.move_cursor(delta);
                    }
                }
                ShellCommand::InsertNewline => {
                    if let TopBar::PhraseEditor(s) = &mut self.top_bar {
                        bar_changed |= s.insert_newline();
                    }
                }
                ShellCommand::ClearBeforeCursor => {
                    let removed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.clear_before_cursor(),
                        TopBar::None => String::new(),
                    };
                    if !removed.is_empty() {
                        self.offer_undo_clear(&removed);
                        bar_changed = true;
                    }
                }
                ShellCommand::PrepareBackspace => {
                    let snap = self.top_bar_text_before_cursor();
                    self.set_before_backspace(&snap);
                }
                ShellCommand::DeleteLine => {
                    let remaining = self.top_bar_text_before_cursor();
                    let to_delete = self.apply_delete_line(&remaining);
                    if !to_delete.is_empty() {
                        let n = to_delete.chars().count();
                        bar_changed |= self.top_bar_delete_backward(n);
                    }
                }
                ShellCommand::DeleteWord => {
                    let remaining = self.top_bar_text_before_cursor();
                    let to_delete = self.apply_delete_word(&remaining);
                    if !to_delete.is_empty() {
                        let n = to_delete.chars().count();
                        bar_changed |= self.top_bar_delete_backward(n);
                    }
                }
                ShellCommand::DeleteDragStep(steps) => {
                    for _ in 0..steps.max(1) {
                        let remaining = self.top_bar_text_before_cursor();
                        let Some(to_delete) = self.apply_delete_drag_step(&remaining) else {
                            break;
                        };
                        if !to_delete.is_empty() {
                            let n = to_delete.chars().count();
                            bar_changed |= self.top_bar_delete_backward(n);
                        }
                    }
                }
                ShellCommand::EndDeleteDrag => {
                    let now = self.top_bar_text_before_cursor();
                    let _ = self.finish_delete_drag(&now);
                }
                ShellCommand::Edit(action) => {
                    bar_changed |= self.apply_edit_to_top_bar(action, &mut out);
                }
                other => out.push(other),
            }
        }

        *commands = out;
        bar_changed
    }

    fn top_bar_text_before_cursor(&self) -> String {
        match &self.top_bar {
            TopBar::PhraseEditor(s) => s.text_before_cursor(),
            TopBar::None => String::new(),
        }
    }

    fn top_bar_delete_backward(&mut self, count: usize) -> bool {
        match &mut self.top_bar {
            TopBar::PhraseEditor(s) => s.delete_backward(count),
            TopBar::None => false,
        }
    }

    fn apply_edit_to_top_bar(&mut self, action: EditAction, out: &mut Vec<ShellCommand>) -> bool {
        let buf = match &mut self.top_bar {
            TopBar::PhraseEditor(s) => s.active_buffer_mut(),
            TopBar::None => return false,
        };
        match action {
            EditAction::Move { direction, .. } => match direction {
                CursorDirection::Up => buf.move_line_up(),
                CursorDirection::Down => buf.move_line_down(),
                CursorDirection::Left => buf.move_cursor(-1),
                CursorDirection::Right => buf.move_cursor(1),
                CursorDirection::Start => buf.move_line_start(),
                CursorDirection::End => buf.move_line_end(),
            },
            EditAction::Copy => {
                if !buf.is_empty() {
                    out.push(ShellCommand::CopyToClipboard(buf.as_str().to_owned()));
                }
                false
            }
            EditAction::Cut => {
                if !buf.is_empty() {
                    out.push(ShellCommand::CopyToClipboard(buf.as_str().to_owned()));
                    buf.clear();
                    true
                } else {
                    false
                }
            }
            EditAction::SelectAll | EditAction::Paste => false,
        }
    }
}
