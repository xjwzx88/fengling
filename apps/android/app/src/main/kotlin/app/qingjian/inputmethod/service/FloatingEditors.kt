package app.qingjian.inputmethod.service

import android.content.Context
import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.core.Engine
import app.qingjian.inputmethod.core.store.ClipboardStore
import app.qingjian.inputmethod.core.store.PhraseItem
import app.qingjian.inputmethod.core.store.PhraseRules
import app.qingjian.inputmethod.panel.PanelKind
import app.qingjian.inputmethod.panel.clipboard.ClipboardPanel
import app.qingjian.inputmethod.panel.editor.FloatingEditor
import app.qingjian.inputmethod.panel.editor.PhraseEditor
import app.qingjian.inputmethod.service.input.Composer
import app.qingjian.inputmethod.theme.Palette

/**
 * 浮在键盘上方接管打字的编辑条生命周期：常用语编辑、剪贴板条编辑。
 * 收起时还回原输入框直通态。
 */
class FloatingEditors(
    private val context: Context,
    private val engine: Engine,
    private val composer: Composer,
    private val host: Host,
) {
    interface Host {
        val clipboardLimit: Int
        val wantsDirectInput: Boolean
        fun writeSettings(block: () -> Unit)
        fun openPanel(kind: PanelKind)
        fun closePanel()
        fun showEditor(editor: View?)
        fun showKeyboard()
        fun phrasesChanged()
        fun abandonSession()
        fun setCodeInputMode(code: Boolean)
    }

    /** 当前打开的浮层编辑条；null 表示未开。 */
    var current: FloatingEditor? = null
        private set

    /** 加 / 改常用语：收起面板，键盘上方摆编辑框，打的字进编辑框；完成或收起回常用语页。 */
    fun editPhrase(phrase: PhraseItem?, group: String) {
        close()
        host.closePanel()
        host.abandonSession()
        val groups = ClipboardStore.phrases(context).groups.let { if (group in it) it else it + group }
        val editor = PhraseEditor(
            context, Palette.of(context), groups, phrase, group,
            onDone = { text, chosenGroup, code ->
                if (phrase == null) {
                    ClipboardStore.addPhrase(context, text, chosenGroup, code)
                } else {
                    ClipboardStore.updatePhrase(context, phrase.index, text, chosenGroup, code)
                }
                if (text.isNotBlank()) ClipboardPanel.lastGroup = chosenGroup.trim().ifEmpty { PhraseRules.defaultGroup }
                host.phrasesChanged()
                close()
                host.openPanel(PanelKind.PHRASES)
            },
            onCancel = {
                close()
                host.openPanel(PanelKind.PHRASES)
            },
            onFocusCode = { code ->
                host.abandonSession()
                composer.directInput = code || host.wantsDirectInput
                host.setCodeInputMode(code)
                host.showKeyboard()
            },
            onCursorMoved = host::abandonSession,
        )
        current = editor
        host.showEditor(editor)
        host.showKeyboard()
    }

    fun editClip(index: Int, text: String) {
        close()
        host.closePanel()
        host.abandonSession()
        val editor = PhraseEditor(
            context, Palette.of(context), emptyList(), null, "",
            onDone = { edited, _, _ ->
                ClipboardStore.edit(context, index, text, edited, host.clipboardLimit)
                ClipboardSync.changed()
                close()
                host.openPanel(PanelKind.CLIPBOARD)
            },
            onCancel = {
                close()
                host.openPanel(PanelKind.CLIPBOARD)
            },
            onFocusCode = {},
            clip = text,
            onCursorMoved = host::abandonSession,
        )
        current = editor
        host.showEditor(editor)
        host.showKeyboard()
    }

    fun close() {
        if (current == null) return
        host.abandonSession()
        host.setCodeInputMode(false)
        current = null
        composer.directInput = host.wantsDirectInput
        host.showEditor(null)
        host.showKeyboard()
    }
}
