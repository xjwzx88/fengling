//! 回放期间按日志里记的方案装配引擎。
//!
//! 每条上屏的 `scheme` 字段写着当时用的是哪套方案（双拼的键或全拼为空），
//! 回放要照着还原；旧日志里的形码或混输方案（如 `wubi`、`huma`、`xiaohe+wubi`）跳过不评。

use std::sync::Arc;

use qingjian_core::{Engine, ShuangpinLayout};
use qingjian_platform::Scheme;

/// 按日志里的方案串装配引擎，并记住当前装的是哪套。
pub struct SchemeSwitcher {
    /// 日志里出现用户双拼方案时用的键位（`--shuangpin` 给的方案目录）；日志里方案键与它的 id 相同才认。
    shuangpin: Option<Arc<ShuangpinLayout>>,
}

impl SchemeSwitcher {
    pub fn new(shuangpin: Option<Arc<ShuangpinLayout>>) -> Self {
        Self { shuangpin }
    }

    /// 这条日志能不能回放：仅回放全拼、内置双拼与匹配的用户双拼方案，跳过形码与混输。
    pub fn can_replay(&self, key: &str) -> bool {
        self.parse(key).is_some()
    }

    /// 按 `key` 装配引擎。
    pub fn apply(&mut self, engine: &mut Engine, key: &str) {
        let Some(pinyin) = self.parse(key) else {
            return;
        };
        match pinyin {
            Scheme::Custom => engine.set_shuangpin_layout(self.shuangpin.clone()),
            _ => engine.set_shuangpin(pinyin.shuangpin()),
        }
    }

    fn parse(&self, key: &str) -> Option<Scheme> {
        parse(key, self.shuangpin.as_deref().map(ShuangpinLayout::key))
    }
}

/// 解析日志里的方案串：空串按全拼，匹配 `custom` 按自定义双拼，其余只接受已知的拼音/双拼方案键。
fn parse(key: &str, custom: Option<&str>) -> Option<Scheme> {
    if key.is_empty() {
        return Some(Scheme::Pinyin);
    }
    if key.contains('+') {
        return None;
    }
    if Some(key) == custom {
        return Some(Scheme::Custom);
    }
    key.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_replayable_pinyin_and_shuangpin_schemes() {
        let switcher = SchemeSwitcher::new(None);
        assert!(switcher.can_replay(""));
        assert!(switcher.can_replay("pinyin"));
        assert!(switcher.can_replay("xiaohe"));
        assert!(!switcher.can_replay("wubi"));
        assert!(!switcher.can_replay("huma"));
        assert!(!switcher.can_replay("xiaohe+wubi"));
    }

    #[test]
    fn parses_schemes_and_rejects_legacy_code_schemes() {
        assert_eq!(parse("", None), Some(Scheme::Pinyin));
        assert_eq!(parse("没见过的写法", None), None);
        assert_eq!(
            parse("xiaohe", None),
            Some(Scheme::Shuangpin(qingjian_core::ShuangpinScheme::Xiaohe))
        );
        assert_eq!(parse("wubi", None), None);
        assert_eq!(parse("huma", None), None);
        assert_eq!(parse("xiaohe+wubi", None), None);
        assert_eq!(parse("pinyin+wubi", None), None);
        assert_eq!(parse("mine", Some("mine")), Some(Scheme::Custom));
        assert_eq!(parse("mine+huma", Some("mine")), None);
        assert_eq!(parse("huma", Some("mine")), None);
    }
}
