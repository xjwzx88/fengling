//! Windows 的字体文件清单：启动只预加载 5 个核心文件（Segoe UI 常规/半粗/粗 + 当前 locale 的 CJK 常规/粗）。
//! 其余字重、其他 CJK 语区、扩展区生僻字（`simsunb.ttf` / `SimsunExtG.ttf`）、装饰符号（`seguisym.ttf`）与彩色 Emoji（`seguiemj.ttf`）
//! 均不预加载，切 locale 或缺字时由 `FontLibrary::font_system` 与 `directwrite::fallback_font_files` 按需拉起。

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

/// Segoe UI 常用加粗字重（半粗、粗）；冷门细/特粗字重按需走回退或字重别名。
pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    let dir = fonts_dir();
    ["seguisb.ttf", "segoeuib.ttf"]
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

/// 某 CJK 区域对应的核心常规/粗体字体文件。
pub(super) fn cjk_fonts_for_region(region: &str) -> Vec<PathBuf> {
    let dir = fonts_dir();
    let files: &[&str] = match region {
        "TC" => &["msjh.ttc", "msjhbd.ttc"],
        "JP" => &["YuGothR.ttc", "YuGothB.ttc"],
        "KR" => &["malgun.ttf", "malgunbd.ttf"],
        _ => &["msyh.ttc", "msyhbd.ttc"],
    };
    files.iter().map(|file| dir.join(file)).collect()
}

/// 启动时加载的脚本字体：仅当前 locale 对应的 CJK 核心字体；符号与生僻字按需走 DirectWrite 回退。
pub(super) fn script_fonts_for_locale(locale: &str) -> Vec<PathBuf> {
    cjk_fonts_for_region(cjk_region_key(locale))
}

/// Emoji 字体（`seguiemj.ttf`）不预加载，实际渲染到彩色表情时由 DirectWrite 缺字回退按需加载并缓存。
pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    Vec::new()
}
