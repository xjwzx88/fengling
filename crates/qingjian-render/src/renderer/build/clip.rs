//! 候选文字与释义的显示截断：只改画出来的样子，上屏的仍是全文（壳按序号上屏，不读这里的文字）。
//! 字宽按壳估矩阵列宽的同一套算：汉字一个字宽、ASCII 不到一个。

use std::borrow::Cow;

use crate::frame::{Frame, Tone};

/// 一条候选最多画几个字宽，超出截尾加「…」。很长的自定义短语（整段回复、模板）不截会把候选窗撑得比屏幕还宽、
/// 一条占满；30 个字宽约是横排一页 5 条常见候选的总宽，整句候选要敲上百个字母才到这么长。
const MAX_TEXT_EMS: f32 = 30.0;

/// 右侧释义（annotation，如 CEDICT 英文释义）最多画几个字宽，超出截尾加「…」，防止单条释义把候选窗拉满整屏。
const MAX_ANNOTATION_EMS: f32 = 28.0;

/// ASCII 字符按几个字宽算，与 Core 估列宽的 `NARROW_EMS` 一致。
const NARROW_EMS: f32 = 0.62;

/// 候选文字或释义里有换行、制表符或超出上限的，换成单行截断后的帧；都不用改时原样借出。
pub(super) fn shown(frame: &Frame) -> Cow<'_, Frame> {
    let fixed_text: Vec<(usize, String)> = frame
        .rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| single_line(&row.text, MAX_TEXT_EMS).map(|text| (i, text)))
        .collect();
    let fixed_ann: Vec<(usize, Vec<(String, Tone)>)> = frame
        .rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            clip_annotation(&row.annotation, MAX_ANNOTATION_EMS).map(|ann| (i, ann))
        })
        .collect();
    if fixed_text.is_empty() && fixed_ann.is_empty() {
        return Cow::Borrowed(frame);
    }
    let mut frame = frame.clone();
    for (i, text) in fixed_text {
        frame.rows[i].show_text(text);
    }
    for (i, ann) in fixed_ann {
        frame.rows[i].annotation = ann;
    }
    Cow::Owned(frame)
}

#[inline]
fn char_width(c: char) -> f32 {
    if c.is_ascii() { NARROW_EMS } else { 1.0 }
}

/// 展平多段释义里的换行/制表符，并在累计字宽超过 `limit` 时截尾加「…」；无需改动返回 `None`。
fn clip_annotation(segments: &[(String, Tone)], limit: f32) -> Option<Vec<(String, Tone)>> {
    if segments.is_empty() {
        return None;
    }
    let has_ctrl = segments.iter().any(|(s, _)| s.contains(['\n', '\r', '\t']));
    let limit_eps = limit + 0.01;
    let total_width: f32 = segments
        .iter()
        .flat_map(|(s, _)| s.chars())
        .map(char_width)
        .sum();
    if !has_ctrl && total_width <= limit_eps {
        return None;
    }

    let flattened: Vec<(String, Tone)> = segments
        .iter()
        .map(|(s, tone)| {
            let flat = if s.contains(['\n', '\r', '\t']) {
                s.replace("\r\n", "↵")
                    .replace(['\n', '\r'], "↵")
                    .replace('\t', "⇥")
            } else {
                s.clone()
            };
            (flat, *tone)
        })
        .collect();
    let flat_width: f32 = flattened
        .iter()
        .flat_map(|(s, _)| s.chars())
        .map(char_width)
        .sum();
    if flat_width <= limit_eps {
        return Some(flattened);
    }

    let mut used = 1.0; // 给末尾「…」预留一个字宽
    let mut out = Vec::with_capacity(flattened.len());
    for (seg, tone) in flattened {
        let mut kept = String::new();
        let mut truncated = false;
        for c in seg.chars() {
            let w = char_width(c);
            if used + w > limit_eps {
                truncated = true;
                break;
            }
            used += w;
            kept.push(c);
        }
        if truncated {
            kept.push('…');
            out.push((kept, tone));
            break;
        }
        out.push((kept, tone));
    }
    Some(out)
}

/// 画成一行：换行画成「↵」、制表符画成「⇥」（多行短语照原样排会把一格撑高），再按 `limit` 截断；
/// 不用改时返回 `None`。
fn single_line(text: &str, limit: f32) -> Option<String> {
    if !text.contains(['\n', '\r', '\t']) {
        return clipped(text, limit);
    }
    let flat = text
        .replace("\r\n", "↵")
        .replace(['\n', '\r'], "↵")
        .replace('\t', "⇥");
    Some(clipped(&flat, limit).unwrap_or(flat))
}

/// 超过 `limit` 个字宽的截尾加「…」（「…」本身占一个字宽）；放得下返回 `None`。
pub(super) fn clipped(text: &str, limit: f32) -> Option<String> {
    // 估宽是浮点累加，留一点余量免得刚好放得下的也被截
    let limit = limit + 0.01;
    if text.chars().map(char_width).sum::<f32>() <= limit {
        return None;
    }
    let mut used = 1.0;
    let kept: String = text
        .chars()
        .take_while(|&c| {
            used += char_width(c);
            used <= limit
        })
        .collect();
    Some(format!("{kept}…"))
}

#[cfg(test)]
mod tests {
    use super::{MAX_ANNOTATION_EMS, MAX_TEXT_EMS, clip_annotation, clipped, shown, single_line};
    use crate::frame::{Frame, Row, Tone};

    #[test]
    fn long_candidates_are_clipped_to_the_column() {
        assert_eq!(clipped("你好", 4.0), None);
        assert_eq!(clipped("你好世界", 4.0), None);
        assert_eq!(clipped("你好世界啊", 4.0).as_deref(), Some("你好世…"));
        assert_eq!(clipped("hello", 4.0), None);
        assert_eq!(clipped("historical", 4.0).as_deref(), Some("hist…"));
    }

    #[test]
    fn multi_line_phrases_are_drawn_on_one_line() {
        assert_eq!(
            single_line("甲\r\n乙\t丙", 30.0).as_deref(),
            Some("甲↵乙⇥丙")
        );
        assert_eq!(
            single_line("一二三\n四五六", 4.0).as_deref(),
            Some("一二三…")
        );
        assert_eq!(single_line("普通候选", 30.0), None);
    }

    #[test]
    fn only_long_rows_change() {
        let long = "长".repeat(40);
        let frame = Frame {
            rows: vec![Row::plain(0, "短语"), Row::plain(1, long.clone())],
            ..Frame::default()
        };
        let shown = shown(&frame);
        assert_eq!(shown.rows[0], frame.rows[0]);
        assert_eq!(
            shown.rows[1].text,
            format!("{}…", "长".repeat(MAX_TEXT_EMS as usize - 1))
        );
        let short = Frame {
            rows: vec![Row::plain(0, "短语")],
            ..Frame::default()
        };
        assert!(matches!(
            super::shown(&short),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn long_and_multiline_annotations_are_clipped() {
        let short = vec![("hello".to_owned(), Tone::Gloss)];
        assert_eq!(clip_annotation(&short, MAX_ANNOTATION_EMS), None);

        let long_cedict = vec![
            (
                "you (informal, as opposed to courteous 您); ".to_owned(),
                Tone::Gloss,
            ),
            (
                "used as a generic pronoun in very long CEDICT glosses".to_owned(),
                Tone::Faint,
            ),
        ];
        let clipped_ann = clip_annotation(&long_cedict, MAX_ANNOTATION_EMS)
            .expect("long CEDICT gloss must be clipped");
        let joined: String = clipped_ann.iter().map(|(s, _)| s.as_str()).collect();
        assert!(joined.ends_with('…'), "expected ellipsis, got: {joined}");
        assert!(
            joined.chars().count() < 50,
            "expected compact gloss, got: {joined}"
        );

        let multiline = vec![("line1\nline2\tcol".to_owned(), Tone::Gloss)];
        let flat = clip_annotation(&multiline, MAX_ANNOTATION_EMS).expect("multiline flattened");
        assert_eq!(flat[0].0, "line1↵line2⇥col");

        let mut row = Row::plain(0, "你");
        row.annotation = long_cedict;
        let frame = Frame {
            rows: vec![row],
            ..Frame::default()
        };
        let out = shown(&frame);
        assert!(matches!(out, std::borrow::Cow::Owned(_)));
        let joined_out: String = out.rows[0]
            .annotation
            .iter()
            .map(|(s, _)| s.as_str())
            .collect();
        assert!(joined_out.ends_with('…'));
    }
}
