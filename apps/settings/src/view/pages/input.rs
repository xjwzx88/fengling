//! 「输入」页：方案（拼音、双拼显示按键）、模糊音与纠错。

use bamboo_slip::taffy::LengthPercentage;
use bamboo_slip::taffy::{Dimension, FlexDirection, FlexWrap, NodeId, Rect, Size, Style};
use bamboo_slip::{
    Branch, Checkbox, RenderError, SettingRow, TextField, Ui, Visual, group, section_title,
};
use fengling_core::FuzzyRules;
use fengling_platform::{KeyHintMode, Scheme};

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{percent_slider, select, toggle_info};
use crate::view::parts::menus::scheme_options;

/// 自定义模糊音输入框的宽：放得下三四条规则。
const FUZZY_CUSTOM_WIDTH: f32 = 220.0;

pub fn input(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();

    let scheme = general.scheme();
    let options = scheme_options(page);
    let current = match general.custom_shuangpin() {
        // 配置里写的方案找不到（目录删了）时照写 id，引擎这时按全拼
        Some(id) => options.iter().find(|(_, key)| *key == id).map_or_else(
            || tr_args("input.missing", &[("id", &id)]),
            |(label, _)| label.clone(),
        ),
        None => scheme.label().to_owned(),
    };
    let names: Vec<&str> = options.iter().map(|(label, _)| label.as_str()).collect();
    let control = select(ui, page, Popup::Scheme, (&current, &names), 160.0, false)?;
    let pinyin = SettingRow::new(tr("input.pinyin"))
        .info(tr("input.pinyin_info_keys"))
        .control(control)
        .build(ui, theme)?;
    let mut rows = vec![if scheme.is_shuangpin() {
        branch(ui, page, "shuangpin", pinyin, |ui| shuangpin(ui, page))?
    } else {
        Branch::leaf(pinyin)
    }];
    // 零声母简写只走全拼切分（纯双拼时不生效）
    let full_pinyin =
        scheme == Scheme::Pinyin || (scheme.is_shuangpin() && general.shuangpin_full_pinyin);
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("input.zero_initial_abbreviation"),
        Some(tr("input.zero_initial_abbreviation_info")),
        ("general", "zero_initial_abbreviation"),
        general.zero_initial_abbreviation,
        !full_pinyin,
    )?));
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("input.hold_selections"),
        Some(tr("input.hold_selections_info")),
        ("general", "hold_selections"),
        general.hold_selections,
        false,
    )?));
    if scheme.is_shuangpin() && Feature::KeyHint.here() {
        rows.push(key_hint(ui, page)?);
    }
    out.push(section_title(ui, theme, tr("input.section_scheme"))?);
    out.push(nested(ui, page, rows)?);

    let fuzzy = fuzzy(ui, page, false)?;
    let custom = fuzzy_custom(ui, page)?;
    out.push(section_title(ui, theme, tr("input.section_fuzzy"))?);
    out.push(group(ui, theme, &[fuzzy, custom])?);

    let correction = toggle_info(
        ui,
        page,
        tr("input.spelling_correction"),
        Some(tr("input.spelling_correction_info")),
        ("general", "spelling_correction"),
        general.spelling_correction,
        false,
    )?;
    let misreading = toggle_info(
        ui,
        page,
        tr("input.misreading_correction"),
        Some(tr("input.misreading_correction_info")),
        ("general", "misreading_correction"),
        general.misreading_correction,
        false,
    )?;
    out.push(section_title(ui, theme, tr("input.section_correction"))?);
    out.push(group(ui, theme, &[correction, misreading])?);

    Ok(out)
}

/// 双拼的四个细项：输入框、候选窗显示按键，同时用全拼，始终允许简拼。
fn shuangpin(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let general = &page.settings.config.general;
    let mut rows = vec![toggle_info(
        ui,
        page,
        tr("input.raw_preedit"),
        Some(tr("input.raw_preedit_info")),
        ("general", "shuangpin_raw_preedit"),
        general.shuangpin_raw_preedit,
        false,
    )?];
    if Feature::ShuangpinRawWindow.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("input.raw_window"),
            Some(tr("input.raw_window_info")),
            ("general", "shuangpin_raw_window"),
            general.shuangpin_raw_window,
            false,
        )?);
    }
    rows.push(toggle_info(
        ui,
        page,
        tr("input.full_pinyin"),
        Some(tr("input.full_pinyin_info")),
        ("general", "shuangpin_full_pinyin"),
        general.shuangpin_full_pinyin,
        false,
    )?);
    rows.push(toggle_info(
        ui,
        page,
        tr("input.shuangpin_abbreviation"),
        Some(tr("input.shuangpin_abbreviation_info")),
        ("general", "shuangpin_abbreviation"),
        general.shuangpin_abbreviation,
        false,
    )?);
    Ok(rows)
}

/// 键位提示（双拼键位）：什么时候弹出、键盘大小、窗口透明度（关着时后两项不能调）。
fn key_hint(ui: &mut Ui<Message>, page: &Page) -> Result<Branch, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let names: Vec<&str> = KeyHintMode::ALL.iter().map(|mode| mode.label()).collect();
    let control = select(
        ui,
        page,
        Popup::KeyHint,
        (general.key_hint.label(), &names),
        120.0,
        false,
    )?;
    let mode = SettingRow::new(tr("input.key_hint"))
        .info(tr("input.key_hint_info"))
        .control(control)
        .build(ui, theme)?;
    let off = general.key_hint == KeyHintMode::Off;
    branch(ui, page, "key-hint", mode, |ui| {
        let size = percent_slider(
            ui,
            page,
            (tr("input.key_hint_size"), ("general", "key_hint_size")),
            general.key_hint_size(),
            (60.0, 150.0),
            off,
        )?;
        let opacity = percent_slider(
            ui,
            page,
            (
                tr("input.key_hint_opacity"),
                ("general", "key_hint_opacity"),
            ),
            general.key_hint_opacity(),
            (30.0, 100.0),
            off,
        )?;
        Ok(vec![size, opacity])
    })
}

/// 内置规则与自定义规则的勾选排成三列；自定义的勾掉是记进 `custom_off`，规则本身还在。
fn fuzzy(ui: &mut Ui<Message>, page: &Page, disabled: bool) -> Result<NodeId, RenderError> {
    let rules = &page.settings.config.fuzzy;
    let mut boxes = Vec::new();
    for key in FuzzyRules::NAMES {
        let on = rules.is_on(key);
        let checkbox = Checkbox::new(on, &FuzzyRules::label(key))
            .disabled(disabled)
            .build(
                ui,
                &page.theme,
                ("fuzzy", key),
                Message::set("fuzzy", key, !on),
            )?;
        boxes.push(checkbox);
    }
    for rule in &rules.custom {
        let on = !rules.custom_off.contains(rule);
        let off: Vec<&String> = if on {
            rules.custom_off.iter().chain([rule]).collect()
        } else {
            rules.custom_off.iter().filter(|r| *r != rule).collect()
        };
        let checkbox = Checkbox::new(on, &FuzzyRules::label(rule))
            .disabled(disabled)
            .build(
                ui,
                &page.theme,
                ("fuzzy-custom", rule.as_str()),
                Message::set("fuzzy", "custom_off", toml_edit::Array::from_iter(off)),
            )?;
        boxes.push(checkbox);
    }
    let mut cells = Vec::new();
    for checkbox in boxes {
        cells.push(ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::percent(1.0 / 3.0),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[checkbox],
        )?);
    }
    let gap = LengthPercentage::length(page.px(14.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: Size {
                width: LengthPercentage::length(0.0),
                height: gap,
            },
            padding: Rect {
                top: gap,
                bottom: gap,
                ..Rect::zero()
            },
            ..Style::default()
        },
        Visual::Group,
        &cells,
    )
}

/// 自定义模糊音：几条 `音=音` 空格隔开，回车或失焦存；认不出的在下面提示。
fn fuzzy_custom(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let id = FieldId::FuzzyCustom;
    let row = SettingRow::new(tr("input.fuzzy_custom")).info(tr("input.fuzzy_custom_info"));
    let Some(edit) = page.settings.fields.get(&id) else {
        return row.build(ui, &page.theme);
    };
    let input = TextField::new(edit)
        .placeholder("ian=iang fa=hua")
        .width(FUZZY_CUSTOM_WIDTH)
        .build(
            ui,
            &page.theme,
            ("field", id),
            move |edit| Message::Edit(id, edit),
            Some(Message::Commit(id)),
            Some(Message::Cancel(id)),
        )?;
    with_notice(ui, page, row.control(input), "fuzzy-custom")
}
