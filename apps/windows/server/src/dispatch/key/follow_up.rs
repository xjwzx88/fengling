//! 上屏后联想态的按键处理：空格直接上屏高亮项、数字键 1–N 上屏对应项、Esc 收起；
//! 其他任意键（字母、标点、回车、退格、方向键、超界数字等）先收起联想条，再交回正常非组句分派。

use fengling_platform::NumpadDigit;
use fengling_platform::protocol::KeyEvent;

use super::{Effect, codes};
use crate::dispatch::Router;

impl Router {
    /// 联想条显示中时拦下属于联想的键；不属于联想的键先清掉联想条再返回 `None` 交给后续正常分派。
    pub(super) fn apply_follow_up_key(&mut self, event: &KeyEvent) -> Option<Effect> {
        if !self.follow_up_active() {
            return None;
        }
        if event.modifiers.has_command_key() || event.modifiers.caps || event.modifiers.english_mode
        {
            self.clear_follow_ups();
            return None;
        }
        if event.virtual_key == codes::ESCAPE {
            self.clear_follow_ups();
            return Some(Effect::Changed(None));
        }
        if (event.virtual_key == codes::SPACE || event.character == Some(' '))
            && !event.modifiers.shift
        {
            return Some(Effect::Changed(self.commit_index(self.highlight)));
        }
        if let Some(digit) = codes::digit(event) {
            let direct_numpad = self.config.numpad_digit == NumpadDigit::Direct
                && (0x60..=0x69).contains(&event.virtual_key);
            if !direct_numpad && let Some(index) = self.slot_index(digit) {
                return Some(Effect::Changed(self.commit_index(index)));
            }
        }
        self.clear_follow_ups();
        None
    }
}
