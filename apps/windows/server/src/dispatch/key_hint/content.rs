//! 键位提示画哪一种键盘。

use qingjian_core::shuangpin::KeyHint;

#[derive(Debug, Clone, PartialEq)]
pub enum KeyHintContent {
    /// 双拼键位，标着这一键按下后能接哪些韵母。
    Shuangpin(KeyHint),
}
