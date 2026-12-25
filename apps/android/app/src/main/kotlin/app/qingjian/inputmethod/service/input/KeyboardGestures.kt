package app.qingjian.inputmethod.service.input

import app.qingjian.inputmethod.keyboard.KeyboardView
import app.qingjian.inputmethod.keyboard.layout.Key

/**
 * 键盘手势的落点：`KeyboardView.Listener` 的实现，把按键、滑行、删除键的拖删与放回转给 [Composer]。
 */
internal class KeyboardGestures(
    private val composer: Composer,
) : KeyboardView.Listener {
    override fun onKey(key: Key, repeat: Boolean) = composer.onKey(key, repeat)

    override fun onKeyChoice(text: String) = composer.onKeyChoice(text)

    override fun onLanguageChoice(index: Int) = composer.chooseLanguage(Language.entries[index])

    override fun onCursorMove(steps: Int) = composer.moveCursor(steps)

    override fun onSideItem(item: String) = composer.onSideItem(item)

    override fun onSwipe(input: String) = composer.onSwipe(input)

    override fun onBackspaceDown() = composer.onBackspaceDown()

    override fun onClearBefore() = composer.clearBefore()

    override fun onDeleteLine() = composer.deleteLine()

    override fun onDeleteWord() = composer.deleteWord()

    override fun onBeginDeleteDrag() = composer.beginDeleteDrag()

    override fun onMoveDeletePointer(steps: Int) = composer.moveDeletePointer(steps)

    override fun onEndDeleteDrag() = composer.endDeleteDrag()

    override fun onVoiceHold(): Boolean = false

    override fun onVoiceDrag(screenX: Float, screenY: Float) {}

    override fun onVoiceRelease(cancel: Boolean) {}
}
