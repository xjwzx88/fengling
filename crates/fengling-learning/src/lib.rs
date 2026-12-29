//! 用户词频学习与输入日志的落盘。
//!
//! [`FrequencyLearner`] 存聚合数据（选择次数、输入串选择、用户词、个人英文词、个人 n-gram，都是 TSV）；
//! [`InputLog`] 逐条记上屏（jsonl），给离线回归评测与个人模型用；[`PanelUsage`] 记面板里的符号、表情各用了几次（`panel-usage.tsv`），排「常用」；
//! [`ClipboardHistory`] 存剪贴板历史（`clipboard.jsonl`，图片另存在 `clipboard-images/`），[`PhraseBook`] 存常用语（`phrases.json`，带输入码的换成自定义短语）。

#![forbid(unsafe_code)]

mod clipboard;
mod error;
mod frequency_learner;
mod input_log;
mod panel_usage;
mod phrase_book;

pub use clipboard::{
    CLIPBOARD_FILE, CLIPBOARD_IMAGE_DIR, ClipboardEntry, ClipboardHistory, DEFAULT_CLIPBOARD_LIMIT,
    MAX_CLIPBOARD_TEXT_CHARS,
};
pub use error::LearningError;
pub use frequency_learner::{
    FrequencyLearner, HabitEntry, HabitKey, HabitKind, HabitSnapshot, ImportHabitsDelta,
    ImportHabitsReport,
};
pub use input_log::InputLog;
pub use panel_usage::{PANEL_USAGE_FILE, PanelUsage};
pub use phrase_book::{DEFAULT_GROUP, MAX_CODE_CHARS, PHRASE_BOOK_FILE, Phrase, PhraseBook};
