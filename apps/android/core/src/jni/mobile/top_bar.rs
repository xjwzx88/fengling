//! 顶部自绘浮条（常用语 / 剪贴板编辑条）的 Android JNI 出口。

use ::jni::JNIEnv;
use ::jni::objects::JObject;
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jlong};

use super::with_handle;

/// 键盘顶上是否开着常用语或剪贴板编辑条。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileHasTopBar<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let open = with_handle(handle, |h| h.keyboard.has_top_bar()).unwrap_or(false);
    if open { JNI_TRUE } else { JNI_FALSE }
}

/// 收起顶部浮条。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileCloseTopBar<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    confirm_translate: jboolean,
) -> jboolean {
    let has_cmds = with_handle(handle, |h| {
        let cmds = h.keyboard.close_top_bar(confirm_translate == JNI_TRUE);
        h.push_commands(cmds)
    })
    .unwrap_or(false);
    if has_cmds { JNI_TRUE } else { JNI_FALSE }
}
