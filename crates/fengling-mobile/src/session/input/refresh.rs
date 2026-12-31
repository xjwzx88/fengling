//! 刷新：按引擎状态重建候选与显示，单字模式与繁体开关，重置会话。

use fengling_core::differs_from_lead;

use crate::session::DisplayCandidate;
use crate::session::input::InputSession;
use crate::session::input::MAX_CANDIDATES;

impl InputSession {
    /// 焦点切换或键盘收起时清空组句并把学习数据落盘。
    pub fn reset(&mut self) {
        self.engine.clear();
        self.engine.cancel_composition_prediction();
        self.local_model.stop_rescoring();
        self.engine.set_rescoring_context(None);
        self.engine.break_chain();
        self.engine.flush_learning();
        self.raw_candidates.items.clear();
        self.batch = 0;
        self.display_candidates.clear();
        self.follow_up_words.clear();
        self.offer_items.clear();
        self.undo_active = false;
        self.undo_anchor = None;
        self.after_contact = None;
        self.after_commit = None;
        self.backspace_started_composing = false;
        self.preedit_at_press = None;
        self.surrounding = None;
        self.sentence_at = None;
        self.cloud_inserted = None;
        self.last_noted_indices.clear();
        self.engine.note_displayed(std::iter::empty());
        self.preedit.clear();
        self.preedit_cursor = 0;
        self.preedit_pinned = (0, 0);
        self.pinyin_choices.clear();
        self.single_chars = false;
    }

    /// 告知引擎当前候选条视口里实际画出的候选下标，供生词本记录「看到」次数（仅计首条展示释义）。
    pub fn note_displayed_indices(&mut self, visible: &[usize]) {
        if self.raw_candidates.items.is_empty() {
            if !self.last_noted_indices.is_empty() {
                self.last_noted_indices.clear();
                self.engine.note_displayed(std::iter::empty());
            }
            return;
        }
        if self.last_noted_indices.as_slice() == visible {
            return;
        }
        self.last_noted_indices.clear();
        self.last_noted_indices.extend_from_slice(visible);
        let shown: Vec<fengling_core::Candidate> = visible
            .iter()
            .filter_map(|&idx| self.shown_candidate(idx))
            .map(|candidate| {
                let mut c = candidate.clone();
                c.translation = c.translation.take().and_then(|t| {
                    t.senses()
                        .first()
                        .cloned()
                        .map(|sense| fengling_core::Translation::new(t.language, vec![sense]))
                });
                c
            })
            .collect();
        self.engine.note_displayed(shown.iter());
    }

    pub(in crate::session::input) fn rebuild_display_candidates(&mut self) {
        let lead = self.raw_candidates.items.first();
        self.display_candidates = self
            .raw_candidates
            .items
            .iter()
            .skip(self.raw_index(0))
            .take(MAX_CANDIDATES)
            .map(|candidate| {
                let diff = if self.candidate_diff_highlight {
                    lead.map_or_else(Vec::new, |first| differs_from_lead(first, candidate))
                } else {
                    Vec::new()
                };
                DisplayCandidate::from(candidate)
                    .with_contact(self.engine.is_contact(&candidate.text))
                    .with_diff(diff)
            })
            .collect();
    }

    pub(in crate::session::input) fn refresh(&mut self) {
        self.local_model.poll_loaded(&mut self.engine);
        self.engine.poll_glosses();
        self.pinyin_choices.clear();
        self.preedit_pinned = (0, 0);
        self.follow_up_words.clear();
        self.offer_items.clear();
        self.undo_active = false;
        self.undo_anchor = None;
        self.after_commit = None;
        self.after_contact = None;
        self.sentence_at = None;
        self.cloud_inserted = None;
        self.last_noted_indices.clear();
        self.batch = 0;
        if self.engine.composition().is_empty() {
            self.local_model.stop_rescoring();
            self.raw_candidates.items.clear();
            self.engine.note_displayed(std::iter::empty());
            self.display_candidates.clear();
            self.preedit.clear();
            self.preedit_cursor = 0;
            self.single_chars = false;
            self.request_prediction();
            return;
        }
        match self.engine.query() {
            Ok(mut query) => {
                self.preedit = query.marked_text();
                self.preedit_cursor = query.marked_cursor();
                let held = query.held.chars().count();
                self.preedit_pinned = (held, held + self.engine.nine_key_pinned());
                self.pinyin_choices = std::mem::take(&mut query.pinyin_choices);
                self.raw_candidates = query.candidates;
                self.annotated = 0;
                self.show_batch(0);
                self.local_model.on_query(&self.engine);
                self.request_prediction();
            }
            Err(error) => {
                tracing::debug!(%error, "mobile query failed, keeping the raw input");
                self.preedit = self.engine.held_text() + self.engine.composition().text();
                self.preedit_cursor = self.preedit.chars().count();
                self.raw_candidates.items.clear();
                self.display_candidates.clear();
            }
        }
    }

    /// 当前是否仅展示单字候选。
    pub fn single_chars(&self) -> bool {
        self.single_chars
    }

    /// 切换「全部 / 单字」候选筛选。
    pub fn toggle_single_chars(&mut self) {
        if !self.is_composing() {
            self.single_chars = false;
            return;
        }
        self.single_chars = self.engine.toggle_single_chars();
        self.refresh();
    }

    /// 重置单字筛选回到全部候选（收起候选网格时调用）。
    pub fn reset_single_chars(&mut self) {
        if self.single_chars {
            self.single_chars = self.engine.toggle_single_chars();
            if self.single_chars {
                self.single_chars = false;
            }
            self.refresh();
        }
    }

    /// 定时检查后台本地神经模型加载与重排结果；候选变化时返回 `true`。
    pub fn tick_neural(&mut self) -> bool {
        let attached = self.local_model.poll_loaded(&mut self.engine);
        if self.engine.composition().is_empty() {
            self.local_model.stop_rescoring();
            return false;
        }
        let rescored = self.local_model.advance(&mut self.engine);
        if !attached && !rescored {
            return false;
        }
        let Ok(mut query) = self.engine.query() else {
            return false;
        };
        if attached && !rescored {
            self.local_model.on_query(&self.engine);
            return false;
        }
        if !self.local_model.in_follow_up() && self.local_model.continue_polling(&mut self.engine) {
            return false;
        }
        self.preedit = query.marked_text();
        self.preedit_cursor = query.marked_cursor();
        let held = query.held.chars().count();
        self.preedit_pinned = (held, held + self.engine.nine_key_pinned());
        self.pinyin_choices = std::mem::take(&mut query.pinyin_choices);
        self.raw_candidates = query.candidates;
        self.annotated = 0;
        self.show_batch(0);
        self.local_model.continue_polling(&mut self.engine);
        true
    }

    /// 当前是否开启繁体输出。
    pub fn traditional(&self) -> bool {
        self.traditional
    }
}
