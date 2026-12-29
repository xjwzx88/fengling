//! 为 Windows MSVC 构建的 TSF DLL 传入模块定义文件（`exports.def`）。
//!
//! 在 32 位 `i686-pc-windows-msvc` 下，`extern "system"`（`stdcall`）会把 COM 入口符号修饰为
//! `_DllRegisterServer@0`、`_DllGetClassObject@12` 等，`SysWOW64\regsvr32.exe` 找不到未修饰名称会静默失败。
//! 通过 `rustc-cdylib-link-arg=/DEF:...` 仅对 `cdylib` 生效（不影响 `rlib` 与单元测试），
//! 确保 32 位与 64 位 DLL 均导出标准未修饰的 COM 入口。

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=exports.def");

    let is_windows = std::env::var_os("CARGO_CFG_WINDOWS").is_some();
    let is_msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    if is_windows && is_msvc {
        let def_path = PathBuf::from(
            std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR should be set"),
        )
        .join("exports.def");
        println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def_path.display());
    }
}
