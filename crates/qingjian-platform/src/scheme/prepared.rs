//! 后台读好的方案；应用时不再访问文件系统。

use super::SchemeSlot;
use crate::Scheme;

/// 方案描述的加载结果，可以跨线程交给输入引擎。
pub struct PreparedScheme {
    /// 加载成功的方案身份。
    pub(super) slot: SchemeSlot,

    /// 配置选择的拼音侧方案。
    pub(super) pinyin: Scheme,
}

impl PreparedScheme {
    /// 配置选择的拼音侧方案。
    pub fn pinyin(&self) -> Scheme {
        self.pinyin
    }
}
