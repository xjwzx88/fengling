//! 自动空格、自定义上屏键与发音快捷键测试。

use super::{compose, key, router};
use qingjian_platform::protocol::{KeyModifiers, KeyOutcome};
use qingjian_platform::{CommitKey, CommitKeys};

/// 自动空格：上屏汉字后接着打数字补空格；退格删掉那个字后不知道上文，不补。
#[test]
fn auto_space_follows_commits_and_backspace() {
    let mut router = router(5);
    router.engine.set_auto_space(true);
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    assert_eq!(
        key(&mut router, 0x20, Some(' '), normal).1.as_deref(),
        Some("你")
    );
    let (outcome, commit, _) = key(&mut router, 0x33, Some('3'), normal);
    assert_eq!(
        (outcome, commit.as_deref()),
        (KeyOutcome::Consumed, Some(" 3"))
    );
    // 数字后面再打数字不补
    assert_eq!(
        key(&mut router, 0x34, Some('4'), normal).0,
        KeyOutcome::Passthrough
    );

    let mut router = super::router(5);
    router.engine.set_auto_space(true);
    compose(&mut router, "ni", normal);
    key(&mut router, 0x20, Some(' '), normal);
    assert_eq!(
        key(&mut router, 0x08, None, normal).0,
        KeyOutcome::Passthrough
    );
    assert_eq!(
        key(&mut router, 0x33, Some('3'), normal).0,
        KeyOutcome::Passthrough
    );
}

/// 上屏键换过（`[shortcut] commit_candidate = "enter"`、`commit_raw = "shift+enter"`）：回车上屏高亮候选、
/// Shift + 回车原样上屏字母，让出去的空格组句中吃掉不做事；一个符号键也能当上屏键。
#[test]
fn rebound_commit_keys_commit_and_free_space_does_nothing() {
    let normal = KeyModifiers::default();
    let shift = KeyModifiers {
        shift: true,
        ..normal
    };
    let mut r = router(4);
    r.config.commit_keys = CommitKeys {
        candidate: CommitKey::ENTER,
        raw: CommitKey::Enter { shift: true },
    };
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, normal).1.as_deref(), Some("第1项"));
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, shift).1.as_deref(), Some("qq"));
    compose(&mut r, "qq", normal);
    let (outcome, commit, _) = key(&mut r, 0x20, Some(' '), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "qq");
    r.config.commit_keys.candidate = CommitKey::Symbol(';');
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("第1项")
    );
}

/// 二三候选直选键只在普通拼音组句里生效：辅码态里按它不选第 2 个候选。
#[test]
fn quick_select_keys_skip_aux_state() {
    let mut router = router(5);
    router.config.quick_select = qingjian_platform::QuickSelectKeys {
        second: Some(','),
        third: Some('\''),
    };
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    assert_eq!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("第2项")
    );
    compose(&mut router, "qq", normal);
    router.engine.enter_aux();
    assert_ne!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("第2项")
    );
}

#[test]
fn configurable_separator_key_maps_to_core_separator_and_can_be_disabled() {
    let mut router = router(5);
    let normal = KeyModifiers::default();

    // 分词键改成 `\`：按 `\` 推入 Core 隔音符 `'`；`'` 不再分词，当标点先上屏候选
    router.config.separator_key = Some('\\');
    compose(&mut router, "ni", normal);
    let (outcome, commit, _) = key(&mut router, 0xDC, Some('\\'), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(router.engine.composition().text(), "ni'");
    key(&mut router, 0x1B, None, normal);
    compose(&mut router, "ni", normal);
    let (outcome, commit, _) = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_some());
    assert!(router.engine.composition().is_empty());

    // 关掉分词键（标点上屏保持缺省）：`'` 同样不进缓冲区
    router.config.separator_key = None;
    compose(&mut router, "ni", normal);
    let (outcome, commit, _) = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_some());
    assert!(router.engine.composition().is_empty());

    // 问字模式里的 `'` 是问题的一部分，不管分词键怎么配都进缓冲区
    compose(&mut router, "umu", normal);
    assert!(router.engine.question_mode());
    let (outcome, commit, _) = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(router.engine.composition().text(), "umu'");
}
