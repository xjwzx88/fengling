//! 键位提示的数据：双拼的键位。壳按它画键盘，什么时候弹出由壳按配置决定。

use super::Engine;
use crate::shuangpin::KeyHint;

impl Engine {
    /// 双拼的键位：开着双拼、缓冲区在解拼音时才有。光标停在中间时按光标前的那段算，与候选一致。
    pub fn key_hint(&self) -> Option<KeyHint> {
        let layout = self.shuangpin.as_deref()?;
        if !self.hint_applies() {
            return None;
        }
        Some(KeyHint::for_keys(layout, self.composition.scope()))
    }

    /// 英文、直输、表达式、问字与符号面板都不画键盘。
    fn hint_applies(&self) -> bool {
        !(self.english_mode()
            || self.raw_mode()
            || self.expression_mode()
            || self.question_mode()
            || self.panel.is_some())
    }
}
