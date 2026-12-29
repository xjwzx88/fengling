//! 复制验证码提示的独立开关，不依赖剪贴板历史记录。

package app.fengling.inputmethod.verification

import android.content.Context
import app.fengling.inputmethod.settings.Settings

object Sources {
    const val CLIPBOARD = "verification_clipboard"

    fun clipboard(context: Context): Boolean = Settings.preferences(context).getBoolean(CLIPBOARD, false)
}
