//! 行内组句防秒杀守卫：
//! 1. 光标紧贴网址（`https://...`、`http://...`、`www....` 等无空白分隔）时提前降级到候选窗模式，
//!    避免在 Chromium / Electron 等富文本编辑器的链接节点边界调用 `StartComposition` 触发 DOM 重建秒杀；
//! 2. 宿主在写入行内拼音时同步或紧随其后回调 `OnCompositionTerminated` 时判为宿主秒杀，
//!    本焦点周期内降级为纯候选窗模式并保住当前组句不断，不再收起候选窗。

use std::time::{Duration, Instant};

/// 宿主刚写完行内拼音后立刻（此窗口内）强行终止组句的判定阈值。
pub(super) const HOSTILE_INLINE_TERMINATE_WINDOW: Duration = Duration::from_millis(250);

/// 连续多少次单字符行内组句被宿主强行终止后也触发降级（兜底宿主主线程卡顿导致回调超过 250 ms）。
const HOSTILE_SINGLE_CHAR_STREAK: u8 = 2;

/// `OnCompositionTerminated` 的归类结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TerminationKind {
    /// 宿主在行内写入期间同步或紧随其后强行终止：本焦点周期降级为候选窗模式，不断当前组句。
    Hostile {
        /// 是否是本焦点周期首次进入降级（用于只记一条日志）。
        first: bool,
        /// 是否在 `update_preedit` 写锁期间同步回调（同步时由外层 `apply` 的 `report_caret` 上报位置）。
        synchronous: bool,
    },
    /// 正常终止（失焦、用户在较长时间后点击别处等）：按原路径清本地状态并标 Server 缓冲过期。
    Normal,
}

#[derive(Clone, Copy, Default)]
pub(super) struct InlinePreeditGuard {
    in_write: bool,
    last_write_at: Option<Instant>,
    last_write_single_char: bool,
    single_char_terminate_streak: u8,
    suppressed: bool,
}

impl InlinePreeditGuard {
    pub(super) fn begin_write(&mut self, now: Instant, preedit: &str) {
        self.in_write = true;
        self.last_write_at = Some(now);
        let single = preedit.chars().count() <= 1;
        self.last_write_single_char = single;
        if !single {
            self.single_char_terminate_streak = 0;
        }
    }

    pub(super) fn end_write(&mut self) {
        self.in_write = false;
    }

    pub(super) fn suppress(&mut self) -> bool {
        let first = !self.suppressed;
        self.suppressed = true;
        first
    }

    pub(super) fn clear_pending(&mut self) {
        self.last_write_at = None;
        self.last_write_single_char = false;
    }

    pub(super) fn on_commit(&mut self) {
        self.single_char_terminate_streak = 0;
    }

    pub(super) fn is_suppressed(&self) -> bool {
        self.suppressed
    }

    /// 宿主回调 `OnCompositionTerminated` 时三判据判定：
    /// 1. 正在 `update_preedit` 内同步触发（`in_write == true`）；
    /// 2. 前台且距离最近一次写入行内拼音不超过 [`HOSTILE_INLINE_TERMINATE_WINDOW`]（瞬杀）；
    /// 3. 前台连续 [`HOSTILE_SINGLE_CHAR_STREAK`] 次单字符组句被终止（兜底卡顿慢杀）。
    pub(super) fn on_terminated(&mut self, now: Instant, foreground: bool) -> TerminationKind {
        let synchronous = self.in_write;
        let started = self.last_write_at.take();
        let was_single = std::mem::take(&mut self.last_write_single_char);
        if !synchronous && !foreground {
            self.single_char_terminate_streak = 0;
            return TerminationKind::Normal;
        }
        let immediate = started
            .is_some_and(|at| now.saturating_duration_since(at) <= HOSTILE_INLINE_TERMINATE_WINDOW);
        if was_single {
            self.single_char_terminate_streak = self.single_char_terminate_streak.saturating_add(1);
        } else {
            self.single_char_terminate_streak = 0;
        }
        if synchronous
            || immediate
            || self.single_char_terminate_streak >= HOSTILE_SINGLE_CHAR_STREAK
        {
            let first = !self.suppressed;
            self.suppressed = true;
            return TerminationKind::Hostile { first, synchronous };
        }
        TerminationKind::Normal
    }

    /// 失去焦点或停用时清掉降级标记，下次切回或换到正常窗口时恢复行内拼音。
    pub(super) fn reset(&mut self) {
        self.in_write = false;
        self.last_write_at = None;
        self.last_write_single_char = false;
        self.single_char_terminate_streak = 0;
        self.suppressed = false;
    }
}

/// 光标前文是否**紧贴**网址结尾（中间没有空格或标点分隔）：
/// 富文本编辑器常把网址包成链接节点，光标紧贴节点末尾建 TSF 行内组句会触发 DOM 规范化秒杀组句。
pub(super) fn ends_with_url(before: &str) -> bool {
    if before.is_empty() || before.ends_with(is_url_boundary) {
        return false;
    }
    let token = match before.rfind(is_url_boundary) {
        Some(idx) => {
            let ch = before[idx..].chars().next().unwrap_or(' ');
            &before[idx + ch.len_utf8()..]
        }
        None => before,
    };
    const PREFIXES: [&str; 6] = [
        "https://", "http://", "ftp://", "mailto:", "file://", "www.",
    ];
    PREFIXES.iter().any(|prefix| {
        token.len() > prefix.len()
            && token
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    })
}

fn is_url_boundary(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '，' | '。'
                | '、'
                | '；'
                | '：'
                | '！'
                | '？'
                | '（'
                | '）'
                | '【'
                | '】'
                | '《'
                | '》'
                | '“'
                | '”'
                | '‘'
                | '’'
                | '"'
                | '\''
                | '('
                | ')'
                | '['
                | ']'
                | '<'
                | '>'
                | ','
                | ';'
        )
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{
        HOSTILE_INLINE_TERMINATE_WINDOW, InlinePreeditGuard, TerminationKind, ends_with_url,
    };

    #[test]
    fn inline_guard_classifies_hostile_and_normal_terminations() {
        let mut guard = InlinePreeditGuard::default();
        let start = Instant::now();
        let slow = start + HOSTILE_INLINE_TERMINATE_WINDOW + Duration::from_millis(100);

        // 多字组句超时才终止（如正常打完拼音点到别处）：正常终止，不降级。
        guard.begin_write(start, "ni");
        guard.end_write();
        assert_eq!(guard.on_terminated(slow, true), TerminationKind::Normal);
        assert!(!guard.is_suppressed());

        // 失焦触发的异步终止：正常终止，不降级。
        guard.begin_write(start, "w");
        guard.end_write();
        assert_eq!(
            guard.on_terminated(start + Duration::from_millis(10), false),
            TerminationKind::Normal
        );
        assert!(!guard.is_suppressed());

        // 正在写入期间同步回调（即便 foreground 标记尚未同步）：必定判为同步秒杀。
        guard.begin_write(start, "w");
        assert_eq!(
            guard.on_terminated(start + Duration::from_millis(1), false),
            TerminationKind::Hostile {
                first: true,
                synchronous: true,
            }
        );
        guard.end_write();
        assert!(guard.is_suppressed());

        // 失焦 reset 后恢复行内拼音。
        guard.reset();
        assert!(!guard.is_suppressed());

        // 偶发 1 次单字慢终止 + 中间有正常上屏：连续计数清零，不误降级。
        guard.begin_write(start, "w");
        guard.end_write();
        assert_eq!(guard.on_terminated(slow, true), TerminationKind::Normal);
        guard.on_commit();
        guard.begin_write(start, "o");
        guard.end_write();
        assert_eq!(guard.on_terminated(slow, true), TerminationKind::Normal);
        assert!(!guard.is_suppressed());

        // 连续第 2 次单字慢终止（兜底卡顿场景）：触发降级。
        guard.begin_write(start, "a");
        guard.end_write();
        assert_eq!(
            guard.on_terminated(slow, true),
            TerminationKind::Hostile {
                first: true,
                synchronous: false,
            }
        );
        assert!(guard.is_suppressed());

        // 再次瞬杀不再重复记首次日志。
        guard.begin_write(start, "b");
        guard.end_write();
        assert_eq!(
            guard.on_terminated(start + Duration::from_millis(15), true),
            TerminationKind::Hostile {
                first: false,
                synchronous: false,
            }
        );
    }

    #[test]
    fn ends_with_url_matches_adjacent_urls_only() {
        assert!(ends_with_url("https://github.com/xjwzx88/fengling"));
        assert!(ends_with_url("看下 http://example.com/a?b=1"));
        assert!(ends_with_url("（https://example.com/path"));
        assert!(ends_with_url("访问 WWW.EXAMPLE.COM/docs"));
        assert!(ends_with_url("联系 mailto:test@example.com"));
        // 已有空格或标点分隔，不再紧贴网址节点
        assert!(!ends_with_url("https://github.com/xjwzx88/fengling "));
        assert!(!ends_with_url("https://github.com/xjwzx88/fengling，"));
        assert!(!ends_with_url("普通中文前文"));
        assert!(!ends_with_url("https://"));
        assert!(!ends_with_url(""));
    }
}
