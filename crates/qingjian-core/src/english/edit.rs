//! 两个小写串是否只差一处编辑（替换、插入、删除、相邻换位）。

/// `a` 与 `b` 相等，或只差一处编辑：换一个字母、多 / 少一个字母、相邻两个字母对调。
/// 英文模式拼错一个字母时用它找词，串都很短，逐字节比就够了。
pub fn within_one_edit(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    match a.len().abs_diff(b.len()) {
        0 => same_length(a, b),
        1 => {
            let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
            one_insertion(short, long)
        }
        _ => false,
    }
}

/// 等长：最多一个位置不同，或恰好相邻两个位置对调。
fn same_length(a: &[u8], b: &[u8]) -> bool {
    let mut differences = a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y);
    let Some((first, _)) = differences.next() else {
        return true;
    };
    match differences.next() {
        None => true,
        Some((second, _)) => {
            second == first + 1
                && a[first] == b[second]
                && a[second] == b[first]
                && differences.next().is_none()
        }
    }
}

/// `long` 去掉一个字节后等于 `short`。
fn one_insertion(short: &[u8], long: &[u8]) -> bool {
    let mut i = 0;
    let mut skipped = false;
    for &byte in long {
        if i < short.len() && short[i] == byte {
            i += 1;
        } else if skipped {
            return false;
        } else {
            skipped = true;
        }
    }
    true
}

/// `a` 与 `b` 的 Optimal String Alignment（含相邻换位）编辑距离不超过 2。
/// 仅在栈上完成带状计算（`MAX_WORD = 48`），零堆分配；先按长度差快速剪枝。
pub fn within_two_edits(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (m, n) = (a.len(), b.len());
    if m.abs_diff(n) > 2 {
        return false;
    }
    if within_one_edit_bytes(a, b) {
        return true;
    }
    const MAX_LEN: usize = 48;
    if m > MAX_LEN || n > MAX_LEN {
        return false;
    }
    // 字符频率下界剪枝：最多 2 处编辑，两串字符计数 L1 差不超过 4
    let mut freq = [0i16; 26];
    let mut ascii_lower = true;
    for &c in a {
        if c.is_ascii_lowercase() {
            freq[(c - b'a') as usize] += 1;
        } else {
            ascii_lower = false;
            break;
        }
    }
    if ascii_lower {
        for &c in b {
            if c.is_ascii_lowercase() {
                freq[(c - b'a') as usize] -= 1;
            } else {
                ascii_lower = false;
                break;
            }
        }
        if ascii_lower {
            let l1: i32 = freq.iter().map(|&d| i32::from(d.abs())).sum();
            if l1 > 4 {
                return false;
            }
        }
    }

    // 栈上滚动三行 OSA (Damerau-Levenshtein) DP，带状提前终止
    let mut prev2 = [3u8; MAX_LEN + 1];
    let mut prev1 = [3u8; MAX_LEN + 1];
    let mut curr = [3u8; MAX_LEN + 1];
    for (j, slot) in prev1.iter_mut().enumerate().take(n + 1) {
        *slot = j.min(3) as u8;
    }
    for i in 1..=m {
        curr.fill(3);
        curr[0] = i.min(3) as u8;
        let j_lo = i.saturating_sub(2).max(1);
        let j_hi = (i + 2).min(n);
        let mut row_min = curr[0];
        for j in j_lo..=j_hi {
            let cost = u8::from(a[i - 1] != b[j - 1]);
            let mut d = (prev1[j] + 1).min(curr[j - 1] + 1).min(prev1[j - 1] + cost);
            if i >= 2 && j >= 2 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(prev2[j - 2] + 1);
            }
            curr[j] = d.min(3);
            row_min = row_min.min(curr[j]);
        }
        if row_min > 2 {
            return false;
        }
        prev2[..=n].copy_from_slice(&prev1[..=n]);
        prev1[..=n].copy_from_slice(&curr[..=n]);
    }
    prev1[n] <= 2
}

fn within_one_edit_bytes(a: &[u8], b: &[u8]) -> bool {
    match a.len().abs_diff(b.len()) {
        0 => same_length(a, b),
        1 => {
            let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
            one_insertion(short, long)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_each_kind_of_edit() {
        assert!(within_one_edit("hello", "hello"));
        assert!(within_one_edit("hallo", "hello")); // 替换
        assert!(within_one_edit("helo", "hello")); // 少一个
        assert!(within_one_edit("helllo", "hello")); // 多一个
        assert!(within_one_edit("hlelo", "hello")); // 换位
        assert!(within_one_edit("ello", "hello")); // 开头少一个
        assert!(within_one_edit("hell", "hello")); // 结尾少一个
    }

    #[test]
    fn rejects_two_edits() {
        assert!(!within_one_edit("hxllx", "hello"));
        assert!(!within_one_edit("hlleo", "hello"));
        assert!(!within_one_edit("he", "hello"));
        assert!(!within_one_edit("hello", "olleh"));
        assert!(!within_one_edit("abcd", "acbe"));
    }

    #[test]
    fn recognizes_two_edits_including_transpositions() {
        assert!(within_two_edits("definately", "definitely"));
        assert!(within_two_edits("kuberntes", "kubernetes"));
        assert!(within_two_edits("progamming", "programming"));
        assert!(within_two_edits("hxllx", "hello"));
        assert!(within_two_edits("hlleo", "hello"));
        assert!(!within_two_edits("abcdef", "uvwxyz"));
        assert!(!within_two_edits("hello", "world"));
    }
}
