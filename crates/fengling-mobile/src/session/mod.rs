//! 移动端输入会话：装配 `fengling-core::Engine`（只读 mmap 词库与轻量章句模型），把按键与候选交互翻译成 `ShellCommand`。

mod assembly;
mod batch;
mod candidate;
mod command;
mod edit;
mod input;
mod language;
mod neural;
mod options;

pub use assembly::assemble_mobile_engine;
pub use batch::CandidateBatch;
pub use candidate::DisplayCandidate;
pub use command::ShellCommand;
pub use edit::{CursorDirection, EditAction};
pub use input::InputSession;
pub use language::InputLanguage;
pub use neural::LocalModelState;
pub use options::MobileOptions;
