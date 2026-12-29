//! 浮动编辑条（常用语编辑框、快捷翻译）的宿主：编辑条挂在键盘上方，开着时停掉统计计数。

package app.fengling.inputmethod.service

import android.view.View
import app.fengling.inputmethod.keyboard.resetSession
import app.fengling.inputmethod.keyboard.setCodeInputMode
import app.fengling.inputmethod.panel.PanelKind
import app.fengling.inputmethod.panel.editor.FloatingEditor
import app.fengling.inputmethod.service.input.wantsDirectInput

internal class EditorsHost(private val service: FenglingInputMethodService) : FloatingEditors.Host {
    override val clipboardLimit: Int get() = service.clipboardLimit

    override val wantsDirectInput: Boolean get() = service.currentInputEditorInfo?.wantsDirectInput() == true

    override fun writeSettings(block: () -> Unit) = service.writeSettings(block)

    override fun openPanel(kind: PanelKind) = service.openPanel(kind)

    override fun closePanel() = service.closePanel()

    override fun showEditor(editor: View?) {
        service.rustRoot?.let { root ->
            root.getChildAt(0)?.takeIf { it is FloatingEditor }?.let(root::removeView)
            editor?.let { root.addView(it, 0) }
        }
        service.panel?.showEditor(editor)
    }

    override fun showKeyboard() = service.showKeyboard()

    override fun phrasesChanged() = service.phrasesChanged()

    override fun abandonSession() {
        service.composer.abandon()
        service.rustKeyboard?.resetSession()
    }

    override fun setCodeInputMode(code: Boolean) {
        service.rustKeyboard?.setCodeInputMode(code)
    }
}
