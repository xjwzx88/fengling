//! 录快捷键的校验测试：能录什么、撞键提示与各平台写法。
use super::*;
use bamboo_slip::Modifiers as Held;

fn press(key: &str, held: Held) -> KeyPress {
    KeyPress::new(KeyCode::Character(key.to_owned()), held)
}

fn alt() -> Held {
    Held {
        alt: true,
        ..Held::default()
    }
}

#[test]
fn aux_key_needs_a_symbol() {
    let config = Config::default();
    assert_eq!(
        Shortcut::AuxCodeKey.accept(&press("/", Held::default()), &config),
        Ok("/".to_owned())
    );
    assert!(
        Shortcut::AuxCodeKey
            .accept(&press("a", Held::default()), &config)
            .is_err()
    );
    assert!(
        Shortcut::AuxCodeKey
            .accept(&press("[", Held::default()), &config)
            .is_err()
    );
    assert!(
        Shortcut::AuxCodeKey
            .accept(&press(";", alt()), &config)
            .is_err()
    );
}

#[test]
fn commit_keys_take_space_enter_or_symbols_and_must_not_clash() {
    bamboo_slip_i18n::pin_locale("zh-Hans");
    let config = Config::default();
    let shift = Held {
        shift: true,
        ..Held::default()
    };
    let enter = |held| KeyPress::new(KeyCode::Enter, held);
    assert_eq!(
        Shortcut::CommitRaw.accept(&enter(shift), &config),
        Ok("shift+enter".to_owned())
    );
    // 回车已经是「上屏敲的字母」，先得把它挪走
    assert_eq!(
        Shortcut::CommitCandidate.accept(&enter(Held::default()), &config),
        Err("跟「上屏敲的字母」重复了".to_owned())
    );
    assert_eq!(
        Shortcut::CommitCandidate.accept(&press(";", Held::default()), &config),
        Err("「;」已经是辅码触发键".to_owned())
    );
    assert_eq!(
        Shortcut::CommitCandidate.accept(&press("/", Held::default()), &config),
        Ok("/".to_owned())
    );
    for bad in [
        press("a", Held::default()),
        press("1", Held::default()),
        press("[", Held::default()),
        KeyPress::new(KeyCode::Tab, Held::default()),
        KeyPress::new(KeyCode::Space, alt()),
    ] {
        assert!(
            Shortcut::CommitCandidate.accept(&bad, &config).is_err(),
            "{bad:?}"
        );
    }
    let mut moved = Config::default();
    moved.shortcut.commit_candidate = CommitKey::Symbol('/');
    assert!(
        Shortcut::AuxCodeKey
            .accept(&press("/", Held::default()), &moved)
            .is_err()
    );
}

#[test]
fn clipboard_hotkey_needs_two_modifiers() {
    let config = Config::default();
    let ctrl_alt = Held {
        control: true,
        alt: true,
        ..Held::default()
    };
    assert_eq!(
        Shortcut::Clipboard.accept(&press("K", ctrl_alt), &config),
        Ok("control+option+k".to_owned())
    );
    for held in [
        Held::default(),
        Held {
            control: true,
            ..Held::default()
        },
        Held {
            shift: true,
            ..Held::default()
        },
    ] {
        assert!(
            Shortcut::Clipboard
                .accept(&press("v", held), &config)
                .is_err()
        );
    }
}

#[test]
fn quick_select_recorders_accept_symbols_and_check_conflicts() {
    bamboo_slip_i18n::pin_locale("zh-Hans");
    let mut config = Config::default();
    // 辅码关着时 `;` 可直接录成选第 2 候选；缺省手动分词键占着 `'`，选第 3 候选录 `'` 会提示撞键，
    // 把手动分词键改到 `\` 或关闭后 `'` 才能录给选第 3 候选
    assert_eq!(
        Shortcut::SelectSecond.accept(&press(";", Held::default()), &config),
        Ok(";".to_owned())
    );
    assert_eq!(
        Shortcut::SelectThird.accept(&press("'", Held::default()), &config),
        Err(format!("跟「{}」重复了", Shortcut::Separator.title()))
    );
    assert_eq!(
        Shortcut::Separator.accept(&press("\\", Held::default()), &config),
        Ok("\\".to_owned())
    );
    config.shortcut.separator = Some('\\');
    assert_eq!(
        Shortcut::SelectThird.accept(&press("'", Held::default()), &config),
        Ok("'".to_owned())
    );
    config.shortcut.separator = Some('\'');
    // 辅码开着时不能与激活的辅码键撞
    config.aux_code.enabled = true;
    assert!(
        Shortcut::SelectSecond
            .accept(&press(";", Held::default()), &config)
            .is_err()
    );
    assert_eq!(
        Shortcut::SelectSecond.accept(&press(",", Held::default()), &config),
        Ok(",".to_owned())
    );
    // 不能与彼此、翻页键、字母数字或带 Ctrl 组合撞
    config.aux_code.enabled = false;
    config.shortcut.select_second = Some(';');
    assert!(
        Shortcut::SelectThird
            .accept(&press(";", Held::default()), &config)
            .is_err()
    );
    for bad in [
        press("a", Held::default()),
        press("2", Held::default()),
        press("[", Held::default()),
        press(";", alt()),
    ] {
        assert!(
            Shortcut::SelectSecond.accept(&bad, &config).is_err(),
            "{bad:?}"
        );
    }
}
