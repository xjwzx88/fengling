//! 拼写纠错：用户敲的拼音「不像话」时（切不干净，或非末尾有简拼 / 残缺音节），
//! 试一处编辑（相邻换位、换一个字母、多一个、少一个）能不能变成每个音节都完整的拼音。
//! 相邻换位另放宽到「末尾音节还没敲完」（`mignt` → `ming t…`、`migntia` → `ming tia…`）：
//! 敲反两个键的人多半还在往下敲，等整个词敲完再纠就晚了一拍。
//!
//! 这里只产生**候选纠正**（变体 + 完整切分），挑哪一个由 Engine 用词库和语言模型定：
//! 纠正后至少要能凑出一个两音节以上的词，否则宁可不纠。学习方面：接受过的纠正按原输入串记选择，
//! 回车原样上屏过的串记成「不纠」，都在 Learner 里。
//!
//! 另一路是音节级的敲错变体（[`typo`]）：每个完整音节一处编辑后仍合法的写法进词图当带代价的边，
//! 由整句转换与词级排序按噪声信道挑；用户接受过的 (敲的, 要的) 音节对记进个人敲错表（Learner），以后那条边更便宜。各项代价与折扣上限收在 [`TypoCosts`] 里。

mod costs;
mod edit;
mod result;
pub mod typo;

pub use costs::TypoCosts;
pub use edit::{Edit, variants};
pub use result::Correction;
pub use typo::TypoKind;

use crate::parser::{self, Segmentation};

/// 少于这么多字母不纠：短串的一处编辑几乎总能凑出别的合法拼音，误纠比不纠更烦。
pub const MIN_LETTERS: usize = 4;

/// 多于这么多字母不纠：变体数量随长度线性涨，而且这么长多半是整句简拼。
pub const MAX_LETTERS: usize = 24;

/// 这段输入是否值得试纠错：纯小写字母、长度在范围内。
pub fn eligible(input: &str) -> bool {
    (MIN_LETTERS..=MAX_LETTERS).contains(&input.len())
        && input.bytes().all(|b| b.is_ascii_lowercase())
}

/// 切出来的拼音「不像话」：有切不动的尾巴，或非末尾的音节里有简拼 / 残缺。
/// 英文补全与拼写纠错都用这个判断。
pub fn unlikely_pinyin(best: Option<&Segmentation>, tail: &str) -> bool {
    !tail.is_empty()
        || best.is_some_and(|best| {
            let count = best.syllables.len();
            best.syllables
                .iter()
                .take(count.saturating_sub(1))
                .any(|s| !s.complete)
        })
}

/// `text` 能否切成每个音节都完整的拼音；能就返回音节最少的那种切分。
pub fn complete_segmentation(text: &str) -> Option<Segmentation> {
    parser::best_complete_segmentation(text)
}

/// `text` 能否切成「每个音节都完整，或只有末尾一个没敲完」的拼音，按解析器的偏好取第一种：
/// `mingt` → `ming t…`，`mingtia` → `ming tia…`（不是 `ming ti a`，正常敲到这里也是这么切的）。
/// 末尾没敲完时至少要有一个完整音节在前，整段都是残缺的不算。
pub fn loose_segmentation(text: &str) -> Option<Segmentation> {
    // 只有「前段完全可切 + 末尾 1..5 字母是合法声母或音节真前缀」才可能存在残尾切分：
    // 存在残尾切分时走 parser::segment 保留音节数优先排序（如 `mingtia` 选 2 音节 `ming'tia` 而非 3 音节 `ming'ti'a`）；
    // 不存在残尾切分时直接走 O(n) 最优完整切分，彻底省去无效换位的多路径搜索。
    let n = text.len();
    let max_tail = (parser::MAX_SYLLABLE_LEN - 1).min(n.saturating_sub(1));
    let has_loose_split = (1..=max_tail).any(|tail_len| {
        let split = n - tail_len;
        let tail = &text[split..];
        (parser::is_syllable_prefix(tail) || parser::INITIALS.contains(&tail))
            && parser::is_fully_segmentable(&text[..split])
    });
    if !has_loose_split {
        return parser::best_complete_segmentation(text);
    }
    parser::segment(text).ok()?.into_iter().find(|s| {
        s.incomplete_count() == 0
            || (s.syllables.len() >= 2 && s.incomplete_count() == 1 && s.last_is_partial())
    })
}

/// 切出来的拼音末尾是个单字母（`mingtai'n`）：可能是合法简拼，也可能是相邻两键敲反了（`mingtain` → `mingtian`）。
pub fn trailing_single_letter(best: Option<&Segmentation>) -> bool {
    best.is_some_and(|best| {
        best.syllables.len() >= 2 && best.syllables.last().is_some_and(|s| s.text.len() == 1)
    })
}

/// 一处编辑后是否有可能切成合法拼音（无假阴性的必要条件）：
/// 每个完整音节至少含 1 个元音（`a/e/i/o/u/v`）、至多含 4 个辅音（`zh/ch/sh` + `ng`），
/// 跨音节交界最多连续 4 个辅音（`ng` + `zh/ch/sh`）；一处编辑至多增 1 元音、减 1 辅音，
/// 且至多劈开一段长度 ≤ 9 的连续辅音团。长纯简拼（如 `wmjtxwqkh`）在此瞬间短路，免枚举数百个变体。
fn can_reach_valid_pinyin_in_one_edit(input: &str) -> bool {
    let mut vowels = 0usize;
    let mut run = 0usize;
    let mut long_runs = 0usize;
    for b in input.bytes() {
        if matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'v') {
            vowels += 1;
            run = 0;
        } else {
            run += 1;
            if run == 5 {
                long_runs += 1;
                if long_runs >= 2 {
                    return false;
                }
            } else if run >= 10 {
                return false;
            }
        }
    }
    let consonants = input.len() - vowels;
    consonants.saturating_sub(1) <= 4 * (vowels + 1)
}

/// `input` 的全部候选纠正：一处编辑之后能完整切分的变体，顺序同 [`variants`]（换位最先）。
///
/// 利用前后缀可达表（`prefix_ok` / `suffix_ok`）与栈上切片校验，在 O(1) 内跳过不可能构成合法音节的编辑位置，
/// 避免为上千个无效变体分配 `String` 或重跑整串切分，与穷举 [`variants`] 结果严格等价。
pub fn candidates(input: &str) -> Vec<Correction> {
    if !eligible(input) || !can_reach_valid_pinyin_in_one_edit(input) {
        return Vec::new();
    }
    let bytes = input.as_bytes();
    let n = bytes.len();

    let mut prefix_ok = [false; MAX_LETTERS + 1];
    prefix_ok[0] = true;
    for start in 0..n {
        if !prefix_ok[start] {
            continue;
        }
        let max_len = parser::MAX_SYLLABLE_LEN.min(n - start);
        for len in 1..=max_len {
            if parser::is_syllable(&input[start..start + len]) {
                prefix_ok[start + len] = true;
            }
        }
    }

    let mut suffix_ok = [false; MAX_LETTERS + 1];
    suffix_ok[n] = true;
    for start in (0..n).rev() {
        let max_len = parser::MAX_SYLLABLE_LEN.min(n - start);
        for len in 1..=max_len {
            if suffix_ok[start + len] && parser::is_syllable(&input[start..start + len]) {
                suffix_ok[start] = true;
                break;
            }
        }
    }

    let mut found: Vec<Correction> = Vec::new();
    let mut buf = [0u8; MAX_LETTERS + 1];
    let mut syl = [0u8; parser::MAX_SYLLABLE_LEN];

    // 1. 相邻换位（至多 n-1 个，允许末尾音节没敲完）
    for i in 0..n.saturating_sub(1) {
        if bytes[i] == bytes[i + 1] {
            continue;
        }
        buf[..n].copy_from_slice(bytes);
        buf.swap(i, i + 1);
        let cand = std::str::from_utf8(&buf[..n]).expect("ascii");
        if let Some(segmentation) = loose_segmentation(cand) {
            found.push(Correction {
                original: input.to_owned(),
                corrected: cand.to_owned(),
                edit: Edit::Transpose {
                    index: i,
                    first: bytes[i] as char,
                    second: bytes[i + 1] as char,
                },
                segmentation,
            });
        }
    }

    // 2. 替换：修改第 i 位后能完整切分 ⇔ 存在 L <= i < R、R - L <= 6 使 prefix_ok[L] && suffix_ok[R] && cand[L..R] 是合法音节
    for i in 0..n {
        let l_min = (i + 1).saturating_sub(parser::MAX_SYLLABLE_LEN);
        let mut windows = [(0usize, 0usize); 36];
        let mut w_count = 0usize;
        for (l, &p_ok) in prefix_ok.iter().enumerate().take(i + 1).skip(l_min) {
            if !p_ok {
                continue;
            }
            let r_max = (l + parser::MAX_SYLLABLE_LEN).min(n);
            for (r, &s_ok) in suffix_ok.iter().enumerate().take(r_max + 1).skip(i + 1) {
                if s_ok {
                    windows[w_count] = (l, r);
                    w_count += 1;
                }
            }
        }
        if w_count == 0 {
            continue;
        }
        buf[..n].copy_from_slice(bytes);
        for letter in b'a'..=b'z' {
            if letter == bytes[i] {
                continue;
            }
            let mut hit = false;
            for &(l, r) in &windows[..w_count] {
                let len = r - l;
                syl[..len].copy_from_slice(&bytes[l..r]);
                syl[i - l] = letter;
                let s = std::str::from_utf8(&syl[..len]).expect("ascii");
                if parser::is_syllable(s) {
                    hit = true;
                    break;
                }
            }
            if !hit {
                continue;
            }
            buf[i] = letter;
            let cand = std::str::from_utf8(&buf[..n]).expect("ascii");
            if let Some(segmentation) = complete_segmentation(cand) {
                found.push(Correction {
                    original: input.to_owned(),
                    corrected: cand.to_owned(),
                    edit: Edit::Substitute {
                        index: i,
                        from: bytes[i] as char,
                    },
                    segmentation,
                });
            }
        }
    }

    // 3. 删除：删掉第 i 位后能完整切分 ⇔ prefix_ok[i] && suffix_ok[i+1]，或存在跨过 i 的单音节 [L, R)
    for i in 0..n {
        let mut hit = prefix_ok[i] && suffix_ok[i + 1];
        if !hit {
            let l_min = i.saturating_sub(parser::MAX_SYLLABLE_LEN - 1);
            'del: for (l, &p_ok) in prefix_ok.iter().enumerate().take(i).skip(l_min) {
                if !p_ok {
                    continue;
                }
                let r_max = (l + parser::MAX_SYLLABLE_LEN + 1).min(n);
                for (r, &s_ok) in suffix_ok.iter().enumerate().take(r_max + 1).skip(i + 2) {
                    if !s_ok {
                        continue;
                    }
                    let left_len = i - l;
                    let right_len = r - (i + 1);
                    let len = left_len + right_len;
                    syl[..left_len].copy_from_slice(&bytes[l..i]);
                    syl[left_len..len].copy_from_slice(&bytes[i + 1..r]);
                    let s = std::str::from_utf8(&syl[..len]).expect("ascii");
                    if parser::is_syllable(s) {
                        hit = true;
                        break 'del;
                    }
                }
            }
        }
        if !hit {
            continue;
        }
        buf[..i].copy_from_slice(&bytes[..i]);
        buf[i..n - 1].copy_from_slice(&bytes[i + 1..]);
        let cand = std::str::from_utf8(&buf[..n - 1]).expect("ascii");
        if let Some(segmentation) = complete_segmentation(cand) {
            found.push(Correction {
                original: input.to_owned(),
                corrected: cand.to_owned(),
                edit: Edit::Delete {
                    index: i,
                    removed: bytes[i] as char,
                },
                segmentation,
            });
        }
    }

    // 4. 插入：在第 i 位插入后能完整切分 ⇔ 存在 L <= i <= R、R + 1 - L <= 6 使 prefix_ok[L] && suffix_ok[R] && 新音节合法
    for i in 0..=n {
        let l_min = (i + 1).saturating_sub(parser::MAX_SYLLABLE_LEN);
        let mut windows = [(0usize, 0usize); 36];
        let mut w_count = 0usize;
        for (l, &p_ok) in prefix_ok.iter().enumerate().take(i + 1).skip(l_min) {
            if !p_ok {
                continue;
            }
            let r_max = (l + parser::MAX_SYLLABLE_LEN - 1).min(n);
            for (r, &s_ok) in suffix_ok.iter().enumerate().take(r_max + 1).skip(i) {
                if s_ok {
                    windows[w_count] = (l, r);
                    w_count += 1;
                }
            }
        }
        if w_count == 0 {
            continue;
        }
        buf[..i].copy_from_slice(&bytes[..i]);
        buf[i + 1..n + 1].copy_from_slice(&bytes[i..]);
        for letter in b'a'..=b'z' {
            let mut hit = false;
            for &(l, r) in &windows[..w_count] {
                let left_len = i - l;
                let right_len = r - i;
                let len = left_len + 1 + right_len;
                syl[..left_len].copy_from_slice(&bytes[l..i]);
                syl[left_len] = letter;
                syl[left_len + 1..len].copy_from_slice(&bytes[i..r]);
                let s = std::str::from_utf8(&syl[..len]).expect("ascii");
                if parser::is_syllable(s) {
                    hit = true;
                    break;
                }
            }
            if !hit {
                continue;
            }
            buf[i] = letter;
            let cand = std::str::from_utf8(&buf[..n + 1]).expect("ascii");
            if let Some(segmentation) = complete_segmentation(cand) {
                found.push(Correction {
                    original: input.to_owned(),
                    corrected: cand.to_owned(),
                    edit: Edit::Insert { index: i },
                    segmentation,
                });
            }
        }
    }

    filter_settled(found)
}

fn filter_settled(found: Vec<Correction>) -> Vec<Correction> {
    let settled = found.iter().any(|c| {
        c.segmentation.incomplete_count() == 0
            && c.segmentation.syllables.len() >= 2
            && !trailing_single_letter(Some(&c.segmentation))
            && !c.edit.touches_last_letter(c.corrected.len())
    });
    if settled {
        found
            .into_iter()
            .filter(|c| c.segmentation.incomplete_count() == 0)
            .collect()
    } else {
        found
    }
}

/// 只试相邻换位的候选纠正（末尾单字母那种「像话但可疑」的输入用，变体只有 n−1 个，每键都试得起）。
pub fn transposition_candidates(input: &str) -> Vec<Correction> {
    let transpositions = variants(input)
        .into_iter()
        .filter(|(edit, _)| matches!(edit, Edit::Transpose { .. }))
        .collect();
    candidates_from(input, transpositions)
}

fn candidates_from(input: &str, variants: Vec<(Edit, String)>) -> Vec<Correction> {
    if !eligible(input) {
        return Vec::new();
    }
    let found: Vec<Correction> = variants
        .into_iter()
        .filter_map(|(edit, corrected)| {
            // 相邻换位的变体允许末尾音节没敲完；其余先用无分配的「能否完整切分」挡掉绝大多数
            let segmentation = if matches!(edit, Edit::Transpose { .. }) {
                loose_segmentation(&corrected)?
            } else if parser::is_fully_segmentable(&corrected) {
                complete_segmentation(&corrected)?
            } else {
                return None;
            };
            Some(Correction {
                original: input.to_owned(),
                corrected,
                edit,
                segmentation,
            })
        })
        .collect();
    // 凑得出「每个音节都完整」的变体时只在这些里挑，末尾没敲完的不参与：残尾按前缀能匹配到高频词，
    // 得分往往压过整段完整的纠正（`keyyi` 删一个 y 是 可以，`ke yi y…` 却出 可以有；`weti` 的 `wei t…` 会抢出 委托）。
    // 末尾是落单单字母的完整变体不算数（`migntia` 换一个字母能凑出 `mian ti a`，那正是「可能敲反了」的可疑切法），
    // 只有一个音节的也不算数（`zehg` 把 h 换成 n 是完整的 `zeng`，但四个字母以上只拼出一个音节多半是还没敲完），
    // 改在刚敲的最后一个键上的也不算数（`zehg` 把 g 换成 a 是完整的 `ze ha`，可 g 是刚敲下去的，
    // 和「删掉刚敲的最后一个字母不算纠正」一个道理）；这些情况下末尾没敲完的 `zhe g…` 仍参与。
    let settled = found.iter().any(|c| {
        c.segmentation.incomplete_count() == 0
            && c.segmentation.syllables.len() >= 2
            && !trailing_single_letter(Some(&c.segmentation))
            && !c.edit.touches_last_letter(c.corrected.len())
    });
    if settled {
        found
            .into_iter()
            .filter(|c| c.segmentation.incomplete_count() == 0)
            .collect()
    } else {
        found
    }
}

/// Levenshtein 编辑距离（按字节，键串都是 ASCII）。
pub(crate) fn edit_distance(a: &str, b: &str) -> usize {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            current[j + 1] = (previous[j] + cost)
                .min(previous[j + 1] + 1)
                .min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligibility_bounds() {
        assert!(!eligible("nih"));
        assert!(eligible("niho"));
        assert!(!eligible("ni'hao"));
        assert!(!eligible(&"a".repeat(MAX_LETTERS + 1)));
    }

    #[test]
    fn unlikely_when_tail_or_inner_abbreviation() {
        let (segs, tail) = (parser::segment("nihao").unwrap(), "");
        assert!(!unlikely_pinyin(segs.first(), tail));
        assert!(unlikely_pinyin(segs.first(), "v"));
        let segs = parser::segment("nihooma").unwrap();
        assert!(unlikely_pinyin(segs.first(), ""));
        // 末尾没打完不算
        let segs = parser::segment("nihaom").unwrap();
        assert!(!unlikely_pinyin(segs.first(), ""));
    }

    #[test]
    fn personal_discount_is_capped() {
        let costs = TypoCosts::default();
        assert_eq!(costs.typo_cost(TypoKind::Transpose, 0), 5.0);
        assert!(costs.typo_cost(TypoKind::Transpose, 2) < 4.0);
        assert!(costs.typo_cost(TypoKind::Missing, 1000) >= 2.5 - 1e-9);
    }

    #[test]
    fn finds_full_syllable_variants() {
        let found = candidates("nihooma");
        let corrected: Vec<&str> = found.iter().map(|c| c.corrected.as_str()).collect();
        assert!(corrected.contains(&"nihaoma"));
        assert!(corrected.contains(&"nihouma"));
        assert!(found.iter().all(|c| c.segmentation.incomplete_count() == 0));
        // 换位也在其中（哪个胜出由 Engine 按词库与语言模型定）
        let found = candidates("nihoama");
        assert!(found.iter().any(
            |c| c.corrected == "nihaoma" && matches!(c.edit, Edit::Transpose { index: 3, .. })
        ));
    }

    #[test]
    fn transposition_may_leave_the_last_syllable_unfinished() {
        // 敲到一半：mignt → ming t…、migntia → ming tia…
        let found = candidates("mignt");
        let unfinished = found
            .iter()
            .find(|c| c.corrected == "mingt")
            .expect("mingt");
        assert!(matches!(unfinished.edit, Edit::Transpose { index: 2, .. }));
        assert_eq!(unfinished.segmentation.joined("'"), "ming't");
        assert!(unfinished.segmentation.last_is_partial());
        let found = candidates("migntia");
        let unfinished = found
            .iter()
            .find(|c| c.corrected == "mingtia")
            .expect("mingtia");
        assert_eq!(unfinished.segmentation.joined("'"), "ming'tia");
        // 替换 / 多敲 / 少敲仍要求每个音节都完整：migna 的替换变体 mingn… 这类不收
        assert!(
            candidates("mignt")
                .iter()
                .filter(|c| !matches!(c.edit, Edit::Transpose { .. }))
                .all(|c| c.segmentation.incomplete_count() == 0)
        );
        // 整段都残缺的不算
        assert!(loose_segmentation("zh").is_none());
        assert!(loose_segmentation("mingt").is_some());
    }

    #[test]
    fn unfinished_variants_yield_to_fully_segmentable_ones() {
        // keyyi 删一个 y 就是完整的 ke yi：换位出来的 ke yi y… 不参与
        let found = candidates("keyyi");
        assert!(found.iter().any(|c| c.corrected == "keyi"));
        assert!(found.iter().all(|c| c.segmentation.incomplete_count() == 0));
        // weti 补一个 n 是 wen ti；yiwne 换位是 yi wen：同样没有残尾变体
        for input in ["weti", "yiwne"] {
            assert!(
                candidates(input)
                    .iter()
                    .all(|c| c.segmentation.incomplete_count() == 0),
                "{input}"
            );
        }
        // zehg 换掉 h 是单音节的 zeng、换掉刚敲的 g 是 ze ha：都不算数，zhe g… 仍在
        assert!(
            candidates("zehg")
                .iter()
                .any(|c| c.corrected == "zheg" && c.segmentation.last_is_partial())
        );
        // migntia 换一个字母能凑出 mian ti a，但末尾落单的 a 不算「完整」：ming tia… 仍在
        assert!(
            candidates("migntia")
                .iter()
                .any(|c| c.corrected == "mingtia" && c.segmentation.last_is_partial())
        );
    }

    #[test]
    fn long_pure_abbreviations_short_circuit_without_false_negatives() {
        // 长纯声母串不可能经由一处编辑变成完整拼音
        assert!(!can_reach_valid_pinyin_in_one_edit("wmjtxwqkh"));
        assert!(!can_reach_valid_pinyin_in_one_edit("jttqhh"));
        assert!(candidates("wmjtxwqkh").is_empty());
        // 边界：zhxng（5 辅音 0 元音）换 x→a 可变成 zhang，不得误短路
        assert!(can_reach_valid_pinyin_in_one_edit("zhxng"));
        assert!(candidates("zhxng").iter().any(|c| c.corrected == "zhang"));
        // 常规错拼正常放行
        assert!(can_reach_valid_pinyin_in_one_edit("nihooma"));
        assert!(can_reach_valid_pinyin_in_one_edit("migntia"));
    }

    #[test]
    fn fast_candidates_match_exhaustive_variants_exactly() {
        for input in [
            "nihoama",
            "nihooma",
            "mignt",
            "migntia",
            "keyyi",
            "weti",
            "yiwne",
            "zehg",
            "zhxng",
            "woxigngxuexi",
            "jintiantianqizhenhhao",
        ] {
            let fast = candidates(input);
            let brute = candidates_from(input, variants(input));
            assert_eq!(fast, brute, "mismatch on {input}");
        }
    }
}
