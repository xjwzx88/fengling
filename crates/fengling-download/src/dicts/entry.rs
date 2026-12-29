//! 清单里的一本词库，字段由词库仓库的 `tools/index.py` 按各本 `dict.toml` 与打好的 `.qjz` 写出。

use fengling_format::{FORMAT_VERSION, Kind};
use serde::Deserialize;

use super::DictKind;
use crate::{Author, Install, Item, Repo, Target, is_safe_name};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DictEntry {
    pub id: String,

    pub name: String,

    /// 能下载的是附加词库。
    pub kind: DictKind,

    /// 预留字段（旧清单的释义表语言代码），兼容反序列化。
    #[serde(default)]
    pub language: Option<String>,

    pub version: String,

    /// Release 标签，`<id>-v<版本>`。
    pub tag: String,

    /// `.qjz` 的大小。
    pub bytes: u64,

    /// 解出来的 `.qj` 的格式版本。
    pub qj_format: u16,

    pub license: String,

    #[serde(default)]
    pub description: String,

    /// 做这本的人或团队；上游与外部贡献者的署名在 `.qj` 元数据里，这里不带。
    #[serde(default)]
    pub author: Author,

    /// 是不是风铃维护的（`official/`），第三方的是 `false`。
    #[serde(default)]
    pub official: bool,
}

impl DictEntry {
    /// 这一版输入法能不能显示它：仅列出附加词库。
    ///
    /// `id` 与 `tag` 会拼进本地路径，不成名字的一律不列出来（清单是远端仓库给的）。
    pub fn listed(&self) -> bool {
        self.kind == DictKind::Extra
            && self.qj_format >= FORMAT_VERSION
            && is_safe_name(&self.id)
            && is_safe_name(&self.tag)
    }

    /// 格式比这一版输入法新：列出来但不能下，提示先更新输入法。
    pub fn needs_newer_app(&self) -> bool {
        self.qj_format > FORMAT_VERSION
    }

    /// 装好后的文件名主干：附加词库在 `downloads/dicts/` 里与导入的同一套开关。
    pub fn stem(&self) -> String {
        self.id.clone()
    }

    pub fn target(&self) -> Target {
        Target {
            item: Item::Dict(self.id.clone()),
            repo: Repo::Dicts,
            tag: self.tag.clone(),
            install: Install::Qjz {
                dest: format!("dicts/{}.qj", self.id),
                kind: Kind::Dictionary,
            },
        }
    }
}
