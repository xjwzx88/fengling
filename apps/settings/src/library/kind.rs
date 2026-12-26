//! 词库的目录、配置项与列文件的方式。

use std::path::{Path, PathBuf};

use qingjian_platform::extra_dictionaries;

use crate::system::paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Dictionary,
}

impl Kind {
    /// 导入、移除的结果显示在哪一行下面。
    pub fn slot(self) -> &'static str {
        match self {
            Self::Dictionary => "dicts",
        }
    }

    /// 配置里记关掉了哪些的那一项。
    pub fn disabled_key(self) -> (&'static str, &'static str) {
        match self {
            Self::Dictionary => ("dictionaries", "disabled"),
        }
    }

    /// 用户导入的放在哪。
    pub fn user_dir(self) -> Option<PathBuf> {
        let dirs = paths::user_dirs()?;
        Some(match self {
            Self::Dictionary => dirs.custom_dicts(),
        })
    }

    /// 列「我的词库」时看哪些目录：还有设置里下载的那些，同一组开关、同样能移除。
    pub fn user_dirs(self) -> Vec<PathBuf> {
        self.user_dir()
            .into_iter()
            .chain(self.downloaded_dir())
            .collect()
    }

    /// 设置里下载的放在哪。
    pub(super) fn downloaded_dir(self) -> Option<PathBuf> {
        match self {
            Self::Dictionary => paths::user_dirs().map(|dirs| dirs.downloaded_dicts()),
        }
    }

    /// 随包的那一份。
    pub(super) fn bundled_dir(self) -> Option<PathBuf> {
        match self {
            Self::Dictionary => super::bundled_dir("dicts"),
        }
    }

    pub(super) fn list(self, dir: &Path) -> Vec<(String, PathBuf)> {
        match self {
            Self::Dictionary => extra_dictionaries::list(dir),
        }
    }
}
