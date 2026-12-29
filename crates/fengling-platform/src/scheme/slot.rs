//! 壳手里「现在装着哪套方案」：按配置装配引擎（全拼 / 内置双拼 / 自定义双拼）。
//!
//! 用户双拼方案只是一张小键位表，每次都重新读，变了才换进引擎。

use std::path::Path;
use std::sync::Arc;

use fengling_core::Engine;

use super::PreparedScheme;
use crate::shuangpin_schemes::{self, ShuangpinSchemeEntry};
use crate::{Config, Scheme, scheme_name};

/// 当前装上的用户双拼方案；没选或没装上为 `None`。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SchemeSlot {
    /// 已装入的用户双拼布局。
    shuangpin: Option<ShuangpinSchemeEntry>,
}

impl SchemeSlot {
    /// 按配置装配引擎（`[general] scheme`：全拼 / 内置双拼 / 用户双拼）。
    /// 用户双拼找不到退回全拼。`bundled` 是随包的 `schemes` 目录。
    pub fn apply(
        &mut self,
        engine: &mut Engine,
        config: &Config,
        user_dir: Option<&Path>,
        bundled: Option<&Path>,
    ) {
        let prepared = self.prepare(config, user_dir, bundled);
        self.apply_prepared(engine, prepared);
    }

    /// 读取方案，供后台线程使用。
    pub fn prepare(
        &self,
        config: &Config,
        user_dir: Option<&Path>,
        bundled: Option<&Path>,
    ) -> PreparedScheme {
        let pinyin = config.general.scheme();
        let id = config.general.custom_shuangpin();
        let shuangpin = match (pinyin, id.as_deref()) {
            (Scheme::Custom, Some(id)) => {
                let found = shuangpin_schemes::find(id, user_dir, bundled);
                if found.is_none() {
                    tracing::warn!(
                        id,
                        "custom shuangpin scheme unavailable, falling back to pinyin"
                    );
                }
                found
            }
            _ => None,
        };
        PreparedScheme {
            slot: Self { shuangpin },
            pinyin,
        }
    }

    /// 应用已经读好的方案，不扫描目录。
    pub fn apply_prepared(&mut self, engine: &mut Engine, prepared: PreparedScheme) {
        if prepared.slot.shuangpin.is_none() || prepared.slot.shuangpin != self.shuangpin {
            match &prepared.slot.shuangpin {
                Some(entry) => engine.set_shuangpin_layout(Some(Arc::clone(&entry.layout))),
                None => engine.set_shuangpin(prepared.pinyin.shuangpin()),
            }
        }
        *self = prepared.slot;
    }

    /// 装上的用户双拼方案的名字。
    pub fn shuangpin_label(&self) -> Option<&str> {
        self.shuangpin.as_ref().map(|entry| entry.label.as_str())
    }

    /// 主题显示的方案名，见 [`scheme_name`]。
    pub fn scheme_name(&self, pinyin: Scheme) -> String {
        scheme_name(pinyin, self.shuangpin_label())
    }
}
