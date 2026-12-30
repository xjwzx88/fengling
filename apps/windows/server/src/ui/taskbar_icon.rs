//! 确保输入法登记的图标文件（`%ProgramData%\Fengling\fengling.ico`）保持为彩色 `fengling.ico`。
//! 老版本写下的单色图标会在 Server 启动时自动覆盖；任务栏在下次切换输入法时重读这个文件。
//! 目录由安装包放开给普通用户写，写不了只记日志。

use std::path::PathBuf;

/// 彩色风铃图标；与 DLL 注册时写的是同一份。
const ICON: &[u8] = include_bytes!("../../../tsf/resources/fengling.ico");

/// 文件已是 `fengling.ico` 就不动；没注册过（文件不在）也不建，免得卸载后留下孤儿文件。
pub(super) fn sync() {
    let Some(path) = path() else {
        return;
    };
    match std::fs::read(&path) {
        Ok(current) if current == ICON => {}
        Ok(_) => {
            if let Err(error) = std::fs::write(&path, ICON) {
                tracing::warn!(%error, path = %path.display(), "failed to rewrite taskbar icon");
            }
        }
        Err(_) => {}
    }
}

fn path() -> Option<PathBuf> {
    std::env::var_os("ProgramData")
        .map(|base| PathBuf::from(base).join("Fengling").join("fengling.ico"))
}
