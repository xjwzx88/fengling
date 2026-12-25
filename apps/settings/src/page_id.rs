//! 设置程序的各页与下一级页，顺序与名字见 docs/design/settings.md。

use crate::i18n::tr;
use crate::support::Feature;
use crate::view::icons::Glyph;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageId {
    Input,
    Candidates,
    Language,
    Appearance,
    MoreThemes,
    Shortcuts,
    Words,
    Phrases,
    Learned,
    Blocked,
    Dictionaries,
    MoreDicts,
    Codes,
    Advanced,
    Experimental,
    About,
}

impl PageId {
    /// 侧栏列出的一级页。
    pub const TOP: [Self; 9] = [
        Self::Input,
        Self::Candidates,
        Self::Language,
        Self::Appearance,
        Self::Shortcuts,
        Self::Words,
        Self::Advanced,
        Self::Experimental,
        Self::About,
    ];

    /// 全部可访问的页（含下一级页），供搜索索引与文档校验遍历。
    pub const ALL: [Self; 16] = [
        Self::Input,
        Self::Candidates,
        Self::Language,
        Self::Appearance,
        Self::MoreThemes,
        Self::Shortcuts,
        Self::Words,
        Self::Phrases,
        Self::Learned,
        Self::Blocked,
        Self::Dictionaries,
        Self::MoreDicts,
        Self::Codes,
        Self::Advanced,
        Self::Experimental,
        Self::About,
    ];

    /// 下一级页所属的上级页；一级页返回 `None`。
    pub fn parent(self) -> Option<Self> {
        match self {
            Self::Phrases
            | Self::Learned
            | Self::Blocked
            | Self::Dictionaries
            | Self::MoreDicts
            | Self::Codes => Some(Self::Words),
            Self::MoreThemes => Some(Self::Appearance),
            _ => None,
        }
    }

    /// 包含数据表格、需要撑满窗口剩余高度的页面。
    pub fn is_table_page(self) -> bool {
        matches!(self, Self::Phrases | Self::Learned | Self::Blocked)
    }

    /// 侧栏里对应的一级页（一级页返回自己，下一级页返回上级页）。
    pub fn top_level(self) -> Self {
        self.parent().unwrap_or(self)
    }

    /// 这个平台显示这一页（实验功能与辅码码表只在做了的平台出现）。
    pub fn shown(self) -> bool {
        match self {
            Self::Codes => Feature::AuxCode.here(),
            _ if self.top_level() == Self::Experimental => {
                Feature::ExperimentalModels.here() || Feature::Clipboard.here()
            }
            _ => true,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Input => tr("page.input"),
            Self::Candidates => tr("page.candidates"),
            Self::Language => tr("page.language"),
            Self::Appearance => tr("page.appearance"),
            Self::MoreThemes => tr("more_themes.title"),
            Self::Shortcuts => tr("page.shortcuts"),
            Self::Words => tr("page.words"),
            Self::Phrases => tr("page.phrases"),
            Self::Learned => tr("words.learned"),
            Self::Blocked => tr("words.blocked"),
            Self::Dictionaries => tr("words.dicts"),
            Self::MoreDicts => tr("words.more"),
            Self::Codes => tr("words.codes"),
            Self::Advanced => tr("page.advanced"),
            Self::Experimental => tr("page.experimental"),
            Self::About => tr("page.about"),
        }
    }

    /// 下一级页的一行简介：登记进搜索索引，让搜简介里的字也能直达这一页。
    pub fn description(self) -> Option<&'static str> {
        match self {
            Self::Phrases => Some(tr("words.phrases_info")),
            Self::Learned => Some(tr("words.learned_info")),
            Self::Blocked => Some(tr("words.blocked_info")),
            Self::Dictionaries => Some(tr("words.dicts_info")),
            Self::Codes => Some(tr("words.codes_info")),
            _ => None,
        }
    }

    pub fn glyph(self) -> Glyph {
        match self.top_level() {
            Self::Input => Glyph::Keyboard,
            Self::Candidates => Glyph::Candidates,
            Self::Language => Glyph::Language,
            Self::Appearance | Self::MoreThemes => Glyph::Appearance,
            Self::Shortcuts => Glyph::Command,
            Self::Words => Glyph::Dictionary,
            Self::Advanced => Glyph::Advanced,
            Self::Experimental => Glyph::Experimental,
            Self::About => Glyph::About,
            Self::Phrases
            | Self::Learned
            | Self::Blocked
            | Self::Dictionaries
            | Self::MoreDicts
            | Self::Codes => Glyph::Dictionary,
        }
    }
}
