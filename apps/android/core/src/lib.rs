//! Android 输入法的 Rust 侧：装配 Engine、把软键盘的操作翻成 Engine 调用、经 JNI 交给 Kotlin 壳。
//!
//! Android 的输入法跑在自己的进程里，没有 Server / 薄壳之分，Engine 直接装在这个 `.so` 里。

mod appearance;
mod assembly;
mod error;
mod frame;
mod handle;
mod jni;
mod mobile_handle;
mod options;
mod session;
mod store;
mod strip;

pub use assembly::assemble;
pub use error::AndroidError;
pub use frame::{Frame, FrameCandidate, FrameSense};
pub use options::InputOptions;
pub use session::Session;
pub use store::{
    CatalogSection, Choice, ClipboardItem, ClipboardRequest, CodeView, DictionaryEntry,
    DictionaryPage, DictionaryRequest, DownloadItem, DownloadPage, DownloadRequest, DownloadState,
    HistoryReplica, PhrasePage, PhraseRequest, PhraseRules, SettingChoices, ShuangpinChoice,
    ShuangpinKeycap, UpdateCheckResult, UpdateInfo, UpdateMirror, UpdateStatus, catalog,
    check_update, clear_learning, clipboard, clipboard_add_image, code_view, dictionaries,
    downloads, export_files, phrase_rules, phrases, setting_choices, shuangpin_choices,
    shuangpin_keycaps, update_status,
};
pub use strip::{StripHit, StripMeta, StripPainter};
