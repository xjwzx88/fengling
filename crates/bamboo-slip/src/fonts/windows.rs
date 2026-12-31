//! Windows 的字体文件清单：Segoe UI、按 locale 懒加载的中日韩字体、Segoe UI Symbol 与 Segoe UI Emoji（COLRv0）。
//! 扩展区生僻字（`simsunb.ttf` / `SimsunExtG.ttf` 等）不预加载，缺字时由 `directwrite::fallback_font_files` 按需拉起。

use std::path::PathBuf;

fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

pub(super) fn ui_fonts() -> Vec<PathBuf> {
    vec![
        fonts_dir().join("segoeui.ttf"),
        fonts_dir().join("arial.ttf"),
    ]
}

/// Segoe UI 的其余字重（样式里要别的字重时用）：细、半细、半粗、粗、特粗各一个文件。
pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    let dir = fonts_dir();
    [
        "segoeuil.ttf",
        "segoeuisl.ttf",
        "seguisb.ttf",
        "segoeuib.ttf",
        "seguibl.ttf",
    ]
    .into_iter()
    .map(|file| dir.join(file))
    .collect()
}

/// 与 `cjk_region::preferred_regions` 对齐的 CJK 区域键：启动只加载当前 locale 所需的那一套，切换 locale 时再按需补装。
pub(super) fn cjk_region_key(locale: &str) -> &'static str {
    if locale.starts_with("ja") {
        "JP"
    } else if locale.starts_with("ko") {
        "KR"
    } else if locale.starts_with("zh-TW")
        || locale.starts_with("zh-HK")
        || locale.starts_with("zh-MO")
    {
        "TC"
    } else {
        "SC"
    }
}

/// 某 CJK 区域对应的系统字体文件。
pub(super) fn cjk_fonts_for_region(region: &str) -> Vec<PathBuf> {
    let dir = fonts_dir();
    let files: &[&str] = match region {
        "TC" => &["msjh.ttc", "msjhbd.ttc", "msjhl.ttc"],
        "JP" => &["YuGothR.ttc", "yugothm.ttc", "YuGothB.ttc", "YuGothL.ttc"],
        "KR" => &["malgun.ttf", "malgunbd.ttf", "malgunsl.ttf"],
        _ => &["msyh.ttc", "msyhbd.ttc", "msyhl.ttc"],
    };
    files.iter().map(|file| dir.join(file)).collect()
}

/// 启动时加载的脚本字体：仅当前 locale 对应的 CJK 字体 + 常用装饰符号字体（➤ 等，#856）。
pub(super) fn script_fonts_for_locale(locale: &str) -> Vec<PathBuf> {
    let mut fonts = cjk_fonts_for_region(cjk_region_key(locale));
    fonts.push(fonts_dir().join("seguisym.ttf"));
    fonts
}

pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    vec![fonts_dir().join("seguiemj.ttf")]
}
