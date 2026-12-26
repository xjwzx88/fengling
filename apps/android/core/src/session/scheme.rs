//! 输入方案与语言的切换：九宫格与十四键、双拼、繁体、中英。

use std::str::FromStr;

use qingjian_core::nine_key::Keypad;
use qingjian_core::{ShuangpinScheme, TraditionalVariant};

use super::Session;
use crate::frame::Frame;

impl Session {
    /// 切换九宫格 / 十四键方案（`keypad` 为 `None` 是全键盘）：组句中的输入先原样上屏（各键盘的缓冲区互不通用）。
    pub fn set_nine_key(&mut self, keypad: Option<Keypad>) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_nine_key(keypad.is_some());
        if let Some(keypad) = keypad {
            self.engine.set_keypad(keypad);
        }
        self.refresh(raw)
    }

    /// 双拼方案（`scheme` 是 Core 的方案名，如 `xiaohe`；空串或认不出为全拼）与 preedit 写法
    /// （`raw_preedit` 显示敲的键，否则展开成全拼，同 PC 的 `shuangpin_raw_preedit`）：组句中的输入先原样上屏。
    pub fn set_shuangpin(&mut self, scheme: &str, raw_preedit: bool) -> Frame {
        let raw = self.engine.take_raw();
        self.engine
            .set_shuangpin(ShuangpinScheme::from_str(scheme).ok());
        self.engine.set_shuangpin_raw_preedit(raw_preedit);
        self.refresh(raw)
    }

    /// 繁体输出开关（功能面板「繁体」）：开着按键盘设置里选的字形（台湾 / 香港 / 通用，缺省台湾）出候选。
    pub fn set_traditional(&mut self, on: bool) -> Frame {
        let variant = if on {
            self.traditional_variant
        } else {
            TraditionalVariant::Off
        };
        self.engine.set_traditional(variant);
        self.refresh(String::new())
    }

    /// 中 / 英切换：组句中的字母先原样上屏。
    pub fn set_english_mode(&mut self, on: bool) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_english_mode(on);
        self.refresh(raw)
    }
}
