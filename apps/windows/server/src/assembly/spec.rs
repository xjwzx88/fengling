use std::path::PathBuf;

use fengling_platform::{DictionariesConfig, UserDirs};

use super::LanguageModelFiles;

/// 装配要用的数据文件。除词库外都可选：缺哪个就少哪个功能。
pub struct AssemblySpec {
    /// 主词库（`.qj` 或 TSV）。
    pub dict: PathBuf,

    /// 英文词表。
    pub english: Option<PathBuf>,

    /// emoji 表（多张合成一张）。
    pub emoji: Vec<PathBuf>,

    /// 语言模型；没有就退化成一元词频整句。
    pub language_model: Option<LanguageModelFiles>,

    /// 随包领域词库目录。
    pub bundled_dicts_dir: Option<PathBuf>,

    /// `[dictionaries]` 配置。
    pub dictionaries: DictionariesConfig,

    /// 屏蔽词。
    pub blocked_words: Vec<fengling_core::BlockedWord>,

    /// 随包年号表（随包根 `data/generated/reigns.tsv`）。
    pub bundled_reigns: Option<PathBuf>,

    /// 随包常见错音纠错表（随包根 `data/generated/misreadings.tsv`）。
    pub bundled_misreadings: Option<PathBuf>,

    /// 随包拆字表与笔顺表的目录（随包根 `data/generated/chars/`，没有就用样例）。
    pub bundled_chars_dir: Option<PathBuf>,

    /// 用户数据（`%APPDATA%\Fengling` 与 `%LOCALAPPDATA%\Fengling`，分类见 `UserDirs`）；没有就都只在内存。
    pub user: Option<UserDirs>,

    /// 是否写输入日志（`[general] input_log`）。
    pub input_log: bool,
}

impl AssemblySpec {
    pub fn new(dict: impl Into<PathBuf>) -> Self {
        Self {
            dict: dict.into(),
            english: None,
            emoji: Vec::new(),
            language_model: None,
            bundled_dicts_dir: None,
            dictionaries: DictionariesConfig::default(),
            blocked_words: Vec::new(),
            bundled_reigns: None,
            bundled_misreadings: None,
            bundled_chars_dir: None,
            user: None,
            input_log: false,
        }
    }
}
