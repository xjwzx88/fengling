//! 快捷键页的「恢复默认」。

use fengling_platform::{KeyCombo, PAGE_KEY_OPTIONS, ShortcutConfig};

use super::Settings;
use crate::support::Feature;

impl Settings {
    /// 快捷键页的各项（含翻页键、模式键）写回缺省；辅码触发键在「输入」页，不动。
    pub(super) fn reset_shortcuts(&mut self) {
        let defaults = ShortcutConfig::default();
        self.write("general", "page_keys", PAGE_KEY_OPTIONS[0]);
        self.write("general", "calendar_shortcuts", true);
        self.write("general", "calendar_shortcuts_first", false);
        self.write(
            "shortcut",
            "expression",
            fengling_core::ModeKeys::key_string(defaults.mode.expression),
        );
        self.write(
            "shortcut",
            "question",
            fengling_core::ModeKeys::key_string(defaults.mode.question),
        );
        self.write("shortcut", "question_mark", defaults.mode.question_mark);
        if Feature::HighlightKeys.here() {
            self.write("shortcut", "highlight_keys", defaults.highlight_keys.key());
        }
        if Feature::ExtraCandidateNavigation.here() {
            self.write(
                "shortcut",
                "extra_candidate_navigation",
                defaults.extra_candidate_navigation,
            );
        }
        if Feature::ExtraPageKeys.here() {
            self.write_list("shortcut", "extra_page_keys", &[]);
        }
        if Feature::TogglePunctuation.here() {
            self.write("shortcut", "toggle_punctuation", "");
        }
        if Feature::ToggleTraditional.here() {
            self.write("shortcut", "toggle_traditional", "");
        }
        if Feature::SingleChars.here() {
            self.write(
                "shortcut",
                "single_chars",
                KeyCombo::SINGLE_CHARS_DEFAULT.key_string(),
            );
        }
        if Feature::NextWord.here() {
            self.write(
                "shortcut",
                "next_word",
                KeyCombo::NEXT_WORD_DEFAULT.key_string(),
            );
        }
        if Feature::SyllableJump.here() {
            self.write("shortcut", "syllable_jump", defaults.syllable_jump);
        }
        if Feature::PickChar.here() {
            self.write("shortcut", "pick_char", "");
        }
        if Feature::CommitKeys.here() {
            self.write(
                "shortcut",
                "commit_candidate",
                defaults.commit_candidate.key_string(),
            );
            self.write("shortcut", "commit_raw", defaults.commit_raw.key_string());
        }
        self.write("shortcut", "select_second", "");
        self.write("shortcut", "select_third", "");
        self.write("shortcut", "separator", "'");
        self.recording = None;
    }
}
