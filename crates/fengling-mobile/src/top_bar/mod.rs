//! 键盘顶部全自绘浮条：常用语 / 剪贴板内联编辑条。
//!
//! 占据画布顶部的 `0..top_bar_height_px` 区域，键盘与候选条整体下移，永不压缩按键高度。

pub(crate) mod buffer;
pub mod phrase_editor;

use bamboo_slip::{Canvas, TextPainter, TouchEvent};

use crate::accessibility::AccessibilityNode;
use crate::layout::KeyboardLayout;
use crate::theme::MobilePalette;
use crate::top_bar::phrase_editor::draw::draw_phrase_editor;
use crate::top_bar::phrase_editor::touch::{
    handle_phrase_editor_touch, phrase_editor_accessibility_nodes,
};
use crate::top_bar::phrase_editor::{EditorField, EditorTarget, PhraseEditorState};

pub use phrase_editor::{CLIP_EDITOR_HEIGHT_PT, PHRASE_EDITOR_HEIGHT_PT};

/// 当前打开在键盘上方的内联浮条。
#[derive(Debug, Clone, Default)]
pub enum TopBar {
    #[default]
    None,
    PhraseEditor(PhraseEditorState),
}

/// 顶栏触摸后要求 `MobileKeyboard` 执行的动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TopBarAction {
    CancelPhrase {
        is_phrase: bool,
    },
    SavePhrase {
        index: Option<usize>,
        text: String,
        group: String,
        code: String,
    },
    SaveClip {
        index: usize,
        text: String,
    },
    SetCodeInputMode(bool),
    CursorMoved,
}

/// 顶栏增量脏矩形比对快照。
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TopBarSnapshot {
    None,
    PhraseEditor {
        target: EditorTarget,
        text: String,
        text_cursor: usize,
        code: String,
        group_index: usize,
        groups_len: usize,
        current_group: String,
        new_group: String,
        creating_group: bool,
        field: EditorField,
        scroll_tenths: i32,
        composing: String,
        composing_cursor: usize,
        palette: MobilePalette,
        width_px: u32,
        height_px: u32,
    },
}

impl TopBar {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn height_pt(&self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::PhraseEditor(state) => state.height_pt(),
        }
    }

    /// 顶栏打开时覆盖键盘回车键的文案（`None` 保持宿主默认）。
    pub fn return_label_override(&self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::PhraseEditor(_) => Some(""),
        }
    }

    pub fn captures_pointer(&self, pointer_id: u64) -> bool {
        match self {
            Self::None => false,
            Self::PhraseEditor(s) => {
                s.active_pointer == Some(pointer_id) || s.dragging_pointer == Some(pointer_id)
            }
        }
    }

    pub fn clear_pointers(&mut self) {
        match self {
            Self::None => {}
            Self::PhraseEditor(s) => {
                s.active_pointer = None;
                s.dragging_pointer = None;
            }
        }
    }

    pub(crate) fn handle_touch(
        &mut self,
        event: TouchEvent,
        layout: &KeyboardLayout,
        painter: &mut TextPainter,
        palette: &MobilePalette,
    ) -> (bool, bool, Vec<TopBarAction>) {
        match self {
            Self::None => (false, false, Vec::new()),
            Self::PhraseEditor(s) => handle_phrase_editor_touch(s, event, layout, painter, palette),
        }
    }

    pub(crate) fn snapshot(
        &self,
        composing: &str,
        composing_cursor: usize,
        palette: &MobilePalette,
        width_px: u32,
        height_px: u32,
    ) -> TopBarSnapshot {
        match self {
            Self::None => TopBarSnapshot::None,
            Self::PhraseEditor(s) => TopBarSnapshot::PhraseEditor {
                target: s.target.clone(),
                text: s.text.as_str().to_owned(),
                text_cursor: s.text.cursor(),
                code: s.code.as_str().to_owned(),
                group_index: s.group_index,
                groups_len: s.groups.len(),
                current_group: s.current_group().to_owned(),
                new_group: s.new_group.as_str().to_owned(),
                creating_group: s.creating_group,
                field: s.field,
                scroll_tenths: (s.text_scroll_px * 10.0).round() as i32,
                composing: composing.to_owned(),
                composing_cursor,
                palette: *palette,
                width_px,
                height_px,
            },
        }
    }

    pub(crate) fn accessibility_nodes(
        &self,
        layout: &KeyboardLayout,
        next_id: &mut u32,
    ) -> Vec<AccessibilityNode> {
        match self {
            Self::None => Vec::new(),
            Self::PhraseEditor(s) => phrase_editor_accessibility_nodes(layout, s, next_id),
        }
    }
}

/// 绘制当前顶部浮条；同时返回需要同步回状态的渲染度量（正文滚动偏移）。
pub(crate) fn draw_top_bar(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    top_bar: &TopBar,
    composing: &str,
    composing_cursor: usize,
) -> Option<TopBarDrawMetrics> {
    if layout.top_bar_height_px <= 0.0 {
        return None;
    }
    match top_bar {
        TopBar::None => None,
        TopBar::PhraseEditor(s) => {
            let scroll = draw_phrase_editor(
                canvas,
                painter,
                layout,
                palette,
                s,
                composing,
                composing_cursor,
            );
            Some(TopBarDrawMetrics::PhraseScroll(scroll))
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum TopBarDrawMetrics {
    PhraseScroll(f32),
}
