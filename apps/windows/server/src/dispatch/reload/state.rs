//! 配置热加载记的状态。

use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use fengling_dictionary::Dictionary;
use fengling_platform::{DictionariesConfig, UpdateConfig, UserDirs, extra_dictionaries};

/// 随包与用户数据目录：启动与热加载用的是同一批（词库）。
/// 分开传参数会越传越长，且热加载与原路径不一致时找不到文件。
#[derive(Debug, Clone, Default)]
pub struct DataDirs {
    /// 用户数据（分类见 `UserDirs`）；没有就都只在内存。
    pub user: Option<UserDirs>,

    /// 随包领域词库目录。
    pub bundled_dicts: Option<PathBuf>,
}

impl DataDirs {
    /// 附加词库：导入的与下载的。
    fn extra_dict_dirs(&self) -> Vec<PathBuf> {
        self.user
            .as_ref()
            .map(UserDirs::extra_dict_dirs)
            .into_iter()
            .flatten()
            .collect()
    }

    /// 附加词库（导入的与下载的）的逐文件快照（路径、mtime、长度）；没有用户目录为空。
    pub(super) fn dict_snapshot(&self) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
        self.extra_dict_dirs()
            .iter()
            .flat_map(|dir| extra_dictionaries::snapshot(dir))
            .collect()
    }
}

/// 热加载状态。
pub(crate) struct ConfigReload {
    /// `config.toml` 路径。
    pub(super) config_path: PathBuf,

    /// 上次看文件的时间（节流用）。
    pub(super) last_check: Instant,

    /// 随包与用户数据目录。
    pub(super) dirs: DataDirs,

    /// 上次看到的 mtime。
    pub(super) last_mtime: Option<SystemTime>,

    /// 上次看到的 `custom-phrases.tsv` mtime：单独改短语时不重解析 `config.toml`。
    pub(super) phrases_mtime: Option<SystemTime>,

    /// 上次看到的 `blocked-words.tsv` mtime：右键屏蔽或设置页改过时重装屏蔽词。
    pub(super) blocked_mtime: Option<SystemTime>,

    /// 已应用的 `[dictionaries]`。
    pub(super) applied_dictionaries: DictionariesConfig,

    /// 最近加载的用户词库文件快照（路径、修改时间、长度）。
    pub(super) dictionary_files: Vec<(PathBuf, Option<SystemTime>, u64)>,

    /// 当前的 `[update]`。
    pub(super) update: UpdateConfig,

    /// 检查更新：结果写进 `cache\update.json`，设置程序的「关于」页读它；拿不到用户目录时没有。
    pub(super) updates: Option<fengling_update::Checker>,
}

impl ConfigReload {
    /// 按上次有效配置装配词库，不把用户目录中的学习数据当作词库。
    pub(super) fn load_dictionaries(&self) -> Vec<Dictionary> {
        let custom_dir = self.dirs.user.as_ref().map(UserDirs::custom_dicts);
        let download_dir = self.dirs.user.as_ref().map(UserDirs::downloaded_dicts);
        let custom_dirs: Vec<&std::path::Path> = custom_dir.iter().map(PathBuf::as_path).collect();
        let download_dirs: Vec<&std::path::Path> =
            download_dir.iter().map(PathBuf::as_path).collect();
        let dictionaries = extra_dictionaries::load(
            self.dirs.bundled_dicts.as_deref(),
            &custom_dirs,
            &download_dirs,
            &self.applied_dictionaries,
        );
        tracing::info!(count = dictionaries.len(), "附加词库已热重装");
        dictionaries
    }
}
