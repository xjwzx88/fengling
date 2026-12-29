//! 输入串与一种拆法的对齐：逐个部件往下吃，每个部件要么吃它的一个读音，要么吃它笔顺的前几笔。
//!
//! 吃完的部分可以停在任意位置——敲到一半就得出候选，所以 `consumed` 是「吃到哪」而不是「是否吃完」。

use super::table::{ChaiziTable, Hit, Split, Tier};

/// 单条拆法栈上缓存上限；汉字拆法通常 2–6 个部件，超出时退回堆分配。
const STACK_PARTS: usize = 16;

/// 对齐的中间过程：走到第几个部件、吃掉几个字节、用了几个笔画 token 与读音 token。
#[derive(Clone, Copy)]
struct State {
    part: usize,
    pos: usize,
    strokes: u32,
    readings: u32,

    /// 这条路上有几个部件只吃了一半读音（s 当 si 的前半）。
    partial: u32,
}

/// 一次对齐的结果，按「吃得最多、切得最省、刚好对上」挑。
#[derive(Clone, Copy)]
struct Best {
    pos: usize,
    strokes: u32,
    readings: u32,
    complete: bool,

    /// 有半读的部件：complete 要跟着算假，否则 s+hui 拼出来的 绘 会压过只走了 氵 的 没。
    partial: u32,
}

impl Best {
    #[inline]
    fn better_than(self, other: Option<Self>) -> bool {
        let Some(other) = other else {
            return true;
        };
        if self.pos != other.pos {
            return self.pos > other.pos;
        }
        if (self.complete && self.partial == 0) != (other.complete && other.partial == 0) {
            return self.complete && self.partial == 0;
        }
        self.strokes + self.readings < other.strokes + other.readings
    }
}

/// 拿 `body` 去对一条拆法，对不上返回 `None`。
pub(super) fn align(table: &ChaiziTable, split: &Split, body: &str) -> Option<Hit> {
    let start = skip_separators(body, 0);
    if start == body.len() {
        return None;
    }

    let mut parts_stack = ['\0'; STACK_PARTS];
    let mut readings_stack = [""; STACK_PARTS];
    let mut count = 0usize;
    let mut overflow = false;

    for (ch, reading_group) in split.parts.chars().zip(split.readings.split('\'')) {
        if count < STACK_PARTS {
            parts_stack[count] = ch;
            readings_stack[count] = reading_group;
            count += 1;
        } else {
            overflow = true;
            break;
        }
    }

    let mut best: Option<Best> = None;
    let initial = State {
        part: 0,
        pos: start,
        strokes: 0,
        readings: 0,
        partial: 0,
    };

    if !overflow {
        walk(
            table,
            &parts_stack[..count],
            &readings_stack[..count],
            body,
            initial,
            &mut best,
        );
    } else {
        let parts: Vec<char> = split.parts.chars().collect();
        let readings: Vec<&'static str> = split.readings.split('\'').collect();
        walk(table, &parts, &readings, body, initial, &mut best);
    }

    let best = best?;
    // 每个读音都只打了一半（ni 加 ha 拼出的 犗）：太弱，不要。
    // 至少得有一个部件是完整读音（叔 = shang 整 + xi 半 + you 整）。
    if best.partial > 0 && best.partial == best.readings {
        return None;
    }
    if best.pos == start {
        return None;
    }
    let tier = if best.strokes == 0 {
        Tier::Reading
    } else if best.readings == 0 {
        Tier::Stroke
    } else {
        Tier::Mixed
    };
    Some(Hit {
        ch: table.char_of(split.entry),
        reading: table.reading_of(split.entry),
        tier,
        consumed: best.pos,
        remaining: 0,
        complete: best.complete && best.partial == 0 && best.pos == body.len(),
        whole: false,
        traditional: split.traditional,
        distance: 0,
    })
}

fn walk(
    table: &ChaiziTable,
    parts: &[char],
    raw_readings: &[&'static str],
    body: &str,
    state: State,
    best: &mut Option<Best>,
) {
    if state.part == parts.len() {
        return;
    }
    let rest = &body[state.pos..];
    if rest.is_empty() {
        return;
    }
    let rest_first = rest.as_bytes()[0];
    let group = raw_readings[state.part];
    for reading in group.split(',') {
        if reading.is_empty() {
            continue;
        }
        match_reading(
            table,
            parts,
            raw_readings,
            body,
            rest,
            rest_first,
            reading,
            state,
            best,
        );
    }
    for &extra in table.alias_readings(parts[state.part]) {
        if extra.is_empty() || group.split(',').any(|existing| existing == extra) {
            continue;
        }
        match_reading(
            table,
            parts,
            raw_readings,
            body,
            rest,
            rest_first,
            extra,
            state,
            best,
        );
    }
    if let Some(sequence) = table.strokes_of(parts[state.part]) {
        let seq_bytes = sequence.as_bytes();
        if seq_bytes.first() == Some(&rest_first) {
            let rest_bytes = rest.as_bytes();
            let max_len = seq_bytes.len().min(rest_bytes.len());
            let mut eaten = 0usize;
            while eaten < max_len && rest_bytes[eaten] == seq_bytes[eaten] {
                eaten += 1;
                let next_pos = skip_separators(body, state.pos + eaten);
                advance(
                    Best {
                        pos: next_pos,
                        strokes: state.strokes + 1,
                        readings: state.readings,
                        complete: state.part + 1 == parts.len(),
                        partial: state.partial,
                    },
                    state,
                    best,
                );
            }
            if eaten > 0 {
                let next_pos = skip_separators(body, state.pos + eaten);
                walk(
                    table,
                    parts,
                    raw_readings,
                    body,
                    State {
                        part: state.part + 1,
                        pos: next_pos,
                        strokes: state.strokes + 1,
                        readings: state.readings,
                        partial: state.partial,
                    },
                    best,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn match_reading(
    table: &ChaiziTable,
    parts: &[char],
    raw_readings: &[&'static str],
    body: &str,
    rest: &str,
    rest_first: u8,
    reading: &str,
    state: State,
    best: &mut Option<Best>,
) {
    // 读音与变体的首字节相同：首字节不对时整条读音（含半读）都不可能匹配
    if reading.as_bytes().first() != Some(&rest_first) {
        return;
    }
    try_form(table, parts, raw_readings, body, rest, reading, state, best);
    // ü 有两种敲法：表里 j、q、x、y 后写 `u`（`yue`），l、n 后写 `v`（`lve`）；
    // 用户可能敲另一种（`yve`、`lue`），这里两种都认。
    let mut alt_buf = [0u8; 16];
    if let Some(alt) = umlaut_variant_into(reading, &mut alt_buf) {
        try_form(table, parts, raw_readings, body, rest, alt, state, best);
    }
}

#[allow(clippy::too_many_arguments)]
fn try_form(
    table: &ChaiziTable,
    parts: &[char],
    raw_readings: &[&'static str],
    body: &str,
    rest: &str,
    form: &str,
    state: State,
    best: &mut Option<Best>,
) {
    if rest.starts_with(form) {
        let next_pos = skip_separators(body, state.pos + form.len());
        advance(
            Best {
                pos: next_pos,
                strokes: state.strokes,
                readings: state.readings + 1,
                complete: state.part + 1 == parts.len(),
                partial: state.partial,
            },
            state,
            best,
        );
        walk(
            table,
            parts,
            raw_readings,
            body,
            State {
                part: state.part + 1,
                pos: next_pos,
                strokes: state.strokes,
                readings: state.readings + 1,
                partial: state.partial,
            },
            best,
        );
    } else {
        // 读音打了一半：`xi` 对 `xiao`（叔 = 上小又，`ushangxiyou`）。试所有能切的前缀长度，
        // 每个长度都往下走一层——中间部件打一半（小 打成 `xi`）也要能接上后面的 `you`。
        // 读音是 ASCII，按字节切不会破字符边界。
        // 从两个字符起算：一个字母太弱，`unihao` 会因此冒出 犗、犕 这类字。
        let form_bytes = form.as_bytes();
        let rest_bytes = rest.as_bytes();
        let limit = rest_bytes.len().min(form_bytes.len());
        for cut in 2..=limit {
            if form_bytes[cut - 1] != rest_bytes[cut - 1] {
                break;
            }
            let next_pos = skip_separators(body, state.pos + cut);
            advance(
                Best {
                    pos: next_pos,
                    strokes: state.strokes,
                    readings: state.readings + 1,
                    complete: false,
                    partial: state.partial + 1,
                },
                state,
                best,
            );
            walk(
                table,
                parts,
                raw_readings,
                body,
                State {
                    part: state.part + 1,
                    pos: next_pos,
                    strokes: state.strokes,
                    readings: state.readings + 1,
                    partial: state.partial + 1,
                },
                best,
            );
        }
    }
}

/// 跳过部件边界处的隔音符 `'`：支持手动切分部件（如 `umu'mu'mu` → 森、`uxi'an` 拆 `xi + an`）。
#[inline]
fn skip_separators(body: &str, mut pos: usize) -> usize {
    let bytes = body.as_bytes();
    while bytes.get(pos) == Some(&b'\'') {
        pos += 1;
    }
    pos
}

/// 记下一个候选（只在这里比较，`State` 本身不参与排序）。
#[inline]
fn advance(candidate: Best, _state: State, best: &mut Option<Best>) {
    if candidate.better_than(*best) {
        *best = Some(candidate);
    }
}

/// 读音的另一种 ü 敲法：`yue` → `yve`、`juan` → `jvan`、`lve` → `lue`。
///
/// 表里 j、q、x、y 后按《汉语拼音方案》省两点写 `u`，l、n 后写 `v`；
/// 用户两种都可能敲（`yve` 想打 月、`lue` 想打 略），匹配时都认一遍。
/// 写进栈缓冲避免热路径堆分配；没有另一种敲法时返回 `None`。
#[inline]
fn umlaut_variant_into<'a>(reading: &str, buf: &'a mut [u8; 16]) -> Option<&'a str> {
    let bytes = reading.as_bytes();
    let len = bytes.len();
    if len == 0 || len > buf.len() {
        return None;
    }
    match bytes[0] {
        b'j' | b'q' | b'x' | b'y' => {
            let at = bytes.iter().position(|&b| b == b'u')?;
            buf[..len].copy_from_slice(bytes);
            buf[at] = b'v';
            // SAFETY: 仅把 ASCII 'u' 替换为 ASCII 'v'，保持合法 UTF-8
            Some(unsafe { std::str::from_utf8_unchecked(&buf[..len]) })
        }
        b'l' | b'n' if bytes.ends_with(b"ve") => {
            buf[..len].copy_from_slice(bytes);
            buf[len - 2] = b'u';
            // SAFETY: 仅把 ASCII 'v' 替换为 ASCII 'u'，保持合法 UTF-8
            Some(unsafe { std::str::from_utf8_unchecked(&buf[..len]) })
        }
        _ => None,
    }
}
