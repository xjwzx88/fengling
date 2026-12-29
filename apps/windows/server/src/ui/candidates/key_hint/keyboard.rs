//! Core 给的双拼键位换成渲染器的键盘（与 macOS 壳 `host::presenting::key_hint` 一致）。

use fengling_core::shuangpin::{KeyHint, KeyState};
use fengling_render::{Keyboard, Keycap, KeycapState};

pub(super) fn shuangpin(hint: &KeyHint) -> Keyboard {
    let rows = hint
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cap| Keycap {
                    label: cap.key.to_ascii_uppercase().to_string(),
                    corner: cap.initial.clone(),
                    lines: cap.finals.clone(),
                    state: match &cap.state {
                        KeyState::Idle => KeycapState::Normal,
                        KeyState::Pressed => KeycapState::Pressed,
                        KeyState::Next(syllable) => KeycapState::Next(syllable.clone()),
                        KeyState::Unavailable => KeycapState::Dimmed,
                    },
                    roots: Vec::new(),
                })
                .collect()
        })
        .collect();
    Keyboard {
        rows,
        locale: String::new(),
    }
}
