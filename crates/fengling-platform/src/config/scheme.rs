//! 拼音侧方案：全拼 / 双拼九套。配置项 `[general] scheme` 的值。
//!
//! 「输入方案是配置项，不是模式」：中英切换始终是布尔，换方案不改变别的方案的既定按键行为。

use std::fmt;
use std::str::FromStr;

use fengling_core::ShuangpinScheme;

use crate::i18n::tr;

/// 拼音侧方案。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Scheme {
    /// 全拼。
    #[default]
    Pinyin,

    /// 双拼，九套键位见 [`ShuangpinScheme`]。
    Shuangpin(ShuangpinScheme),

    /// 用户自己的双拼方案：`[general] scheme` 写的是 `schemes/<id>/` 的 id（见 [`crate::shuangpin_schemes`]），
    /// 具体是哪套由 [`super::GeneralConfig::custom_shuangpin`] 给。不在 [`Self::ALL`] 里：有哪些要去目录里找。
    Custom,
}

impl Scheme {
    /// 全部方案，设置界面与状态条按这个顺序列。
    pub const ALL: [Self; 10] = [
        Self::Pinyin,
        Self::Shuangpin(ShuangpinScheme::Xiaohe),
        Self::Shuangpin(ShuangpinScheme::Ziranma),
        Self::Shuangpin(ShuangpinScheme::Microsoft),
        Self::Shuangpin(ShuangpinScheme::Sogou),
        Self::Shuangpin(ShuangpinScheme::Abc),
        Self::Shuangpin(ShuangpinScheme::Xiaolang),
        Self::Shuangpin(ShuangpinScheme::Shoudao),
        Self::Shuangpin(ShuangpinScheme::Jiajia),
        Self::Shuangpin(ShuangpinScheme::Ziguang),
    ];

    /// 配置文件里的写法。`const`：设置界面按 [`Self::ALL`] 直接建常量表，不再手抄一份。
    pub const fn key(self) -> &'static str {
        match self {
            Self::Pinyin => "pinyin",
            Self::Shuangpin(scheme) => scheme.key(),
            Self::Custom => "custom",
        }
    }

    /// 界面上的名字（随界面语言）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Pinyin => tr("scheme.pinyin"),
            Self::Shuangpin(scheme) => scheme.label(),
            Self::Custom => tr("scheme.custom"),
        }
    }

    /// 这套方案是双拼时是哪一套；装配引擎用（不是双拼时为 `None`）。
    pub const fn shuangpin(self) -> Option<ShuangpinScheme> {
        match self {
            Self::Shuangpin(scheme) => Some(scheme),
            _ => None,
        }
    }

    /// 这套方案是否为双拼方案（内置或用户的）。
    pub const fn is_shuangpin(self) -> bool {
        matches!(self, Self::Shuangpin(_) | Self::Custom)
    }

    /// 日志里的写法：全拼为空串（老日志里没有这个字段就是全拼），其余同 [`Self::key`]。
    pub const fn log_key(self) -> &'static str {
        match self {
            Self::Pinyin => "",
            other => other.key(),
        }
    }
}

/// 主题显示的方案名，总有内容。
/// `shuangpin` 是装上的用户双拼方案的名字（[`Scheme::Custom`] 没装上时按全拼算，与引擎一致）。
pub fn scheme_name(pinyin: Scheme, shuangpin: Option<&str>) -> String {
    match (pinyin, shuangpin) {
        (Scheme::Custom, Some(label)) => label.to_owned(),
        (Scheme::Custom, None) => Scheme::Pinyin.label().to_owned(),
        (other, _) => other.label().to_owned(),
    }
}

impl FromStr for Scheme {
    type Err = String;

    /// 认不出来的写法报错，由调用方决定退回什么（配置层退回全拼并警告）。
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim() {
            "" | "pinyin" => Ok(Self::Pinyin),
            other => other.parse().map(Self::Shuangpin),
        }
    }
}

impl fmt::Display for Scheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_name_always_says_something() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        assert_eq!(scheme_name(Scheme::Pinyin, None), tr("scheme.pinyin"));
        assert_eq!(scheme_name(Scheme::Custom, Some("我的双拼")), "我的双拼");
        assert_eq!(scheme_name(Scheme::Custom, None), tr("scheme.pinyin"));
    }

    #[test]
    fn parses_every_key_it_prints() {
        for scheme in Scheme::ALL {
            assert_eq!(scheme.key().parse::<Scheme>(), Ok(scheme), "{scheme}");
        }
    }

    #[test]
    fn empty_and_unknown_spellings() {
        assert_eq!("".parse::<Scheme>(), Ok(Scheme::Pinyin));
        assert_eq!(" pinyin ".parse::<Scheme>(), Ok(Scheme::Pinyin));
        assert!("none".parse::<Scheme>().is_err());
        assert!("wubi86".parse::<Scheme>().is_err());
        assert!("flypy".parse::<Scheme>().is_err());
    }
}
