package app.qingjian.inputmethod.core

import android.content.Context
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import app.qingjian.inputmethod.core.frame.Frame
import app.qingjian.inputmethod.core.strip.StripImage
import app.qingjian.inputmethod.keyboard.RustKeyboardView
import java.io.File
import java.nio.ByteBuffer
import kotlin.concurrent.thread
import org.json.JSONObject

/**
 * Rust Engine 的句柄。解随包数据和装配都慢（首次要解几十 MB），放后台线程；
 * 没装好之前 [ready] 为 false，壳把按键原样交给应用。
 */
class Engine(
    context: Context,
    private val onReady: () -> Unit,
) {
    private val app = context.applicationContext
    private var handle = 0L
    private var closed = false
    private val density = context.resources.displayMetrics.density

    /** 第几次装配；卸下或重装时加一，晚到的旧装配结果直接销毁。 */
    private var generation = 0

    /** 候选条的像素中转与位图，只增不减地复用：每次敲键都画一帧，不能每次新开几 MB。 */
    private var stripBuffer: ByteBuffer? = null
    private var stripBitmap: Bitmap? = null

    /** 候选条的主题与字号档；引擎（重新）装好时照这份交过去。 */
    private var appearance: Pair<String, Float>? = null

    val ready: Boolean get() = handle != 0L

    init {
        live += this
        load()
    }

    private fun load() {
        val main = Handler(Looper.getMainLooper())
        val loading = ++generation
        thread(name = "qingjian-engine-load") {
            val dataDir = BundledData.ensure(app)
            val created = Native.create(dataDir.path, userDir(app).path)
            main.post {
                if (closed || loading != generation) {
                    Native.destroy(created)
                } else {
                    handle = created
                    appearance?.let { (theme, scale) -> if (ready) Native.setAppearance(handle, theme, scale) }
                    if (ready) onReady()
                }
            }
        }
    }

    /** 落盘并销毁 Rust 侧，装配到一半的作废；之后 [load] 重来。 */
    private fun unload() {
        generation++
        if (ready) Native.destroy(handle)
        handle = 0
    }

    fun push(codePoint: Int): Frame = Frame.parse(Native.push(handle, codePoint))

    fun backspace(repeat: Boolean): Frame = Frame.parse(Native.backspace(handle, repeat))

    /** 滑完一笔：解出的字母进组句，同一个个点出来。 */
    fun swipe(input: String): Frame = Frame.parse(Native.swipe(handle, input))

    fun decodeSwipe(input: String): String = if (ready) Native.decodeSwipe(handle, input).orEmpty() else ""

    fun select(index: Int): Frame = Frame.parse(Native.select(handle, index))

    fun toggleSingleChars(): Frame = Frame.parse(Native.toggleSingleChars(handle))

    fun moveCaret(index: Int): Frame = Frame.parse(Native.moveCaret(handle, index))

    fun selectTranslation(index: Int, sense: Int): Frame =
        Frame.parse(Native.selectTranslation(handle, index, sense))

    fun forget(index: Int): Frame = Frame.parse(Native.forget(handle, index))

    fun commitRaw(): Frame = Frame.parse(Native.commitRaw(handle))

    fun clear(): Frame = Frame.parse(Native.clear(handle))

    /** 删掉组句里光标前的一个音节：拖删「中文逐字」开着时的一步，边界由 Core 的切分定。 */
    fun deleteSyllable(): Frame = Frame.parse(Native.deleteSyllable(handle))

    fun cleared(text: String): Frame = Frame.parse(Native.cleared(handle, text))

    fun hasOffer(): Boolean = ready && Native.hasOffer(handle)

    fun setNineKey(on: Boolean, fourteen: Boolean): Frame = Frame.parse(Native.setNineKey(handle, on, fourteen))

    fun pin(alternative: String): Frame = Frame.parse(Native.pin(handle, alternative))

    fun setEnglishMode(on: Boolean): Frame = Frame.parse(Native.setEnglishMode(handle, on))

    fun setZhuyin(on: Boolean): Frame = Frame.parse(Native.setZhuyin(handle, on))

    fun setShuangpin(scheme: String, rawPreedit: Boolean): Frame = Frame.parse(Native.setShuangpin(handle, scheme, rawPreedit))

    fun setWubi(on: Boolean, mixed: Boolean, clearOnEmpty: Boolean): Frame =
        Frame.parse(Native.setWubi(handle, on, mixed, clearOnEmpty))

    fun setOptions(options: InputOptions): Frame = Frame.parse(Native.setOptions(handle, options.toJson()))

    /** 中文标点键：Core 按设置转全角或原样；引擎没装好原样。 */
    fun punctuate(c: Char): String = (if (ready) Native.punctuate(handle, c) else null) ?: c.toString()

    /** 成对符号（#928）：见 [Native.pairPunctuation]；引擎没装好照常上屏。 */
    fun pairPunctuation(text: String, english: Boolean): String? =
        if (ready) Native.pairPunctuation(handle, text, english) else null

    /**
     * 光标前那个「词」有多长（按 UTF-16 单位算，与 `deleteSurroundingText` 一致）：删一词手势按它定边界。
     *
     * 规则在 `qingjian_core::text::word_tail_length`，各平台共用一份；引擎没装好回 0（不删）。
     */
    fun wordTailLength(before: String): Int = if (ready) Native.wordTailLength(before) else 0

    /** 这个字符算不算「一个词里的字符」，与 [wordTailLength] 同一套规则。 */
    fun isWordChar(c: Char): Boolean = ready && Native.isWordChar(c)

    /** 汉字判定走 Rust，壳里不再自己写一份区间表。 */
    fun isHan(c: Char): Boolean = ready && Native.isHan(c)

    /** 没在组句时的退格：刚补完一对时回这一对，见 [Native.pairBackspace]。 */
    fun pairBackspace(): String? = if (ready) Native.pairBackspace(handle) else null

    /** 拆词；引擎没装好时一字一块。 */
    fun textPieces(text: String): List<String> {
        val json = if (ready) Native.textPieces(handle, text) else null
        json ?: return text.map(Char::toString)
        val array = org.json.JSONArray(json)
        return List(array.length(), array::getString)
    }

    fun reloadPhrases(userDir: String) {
        if (ready) Native.reloadPhrases(handle, userDir)
    }

    fun setPrivate(private: Boolean) {
        if (ready) Native.setPrivate(handle, private)
    }

    /** 交通讯录（见 [Native.setContacts]）；引擎还没装好返回 -1。 */
    fun setContacts(contacts: String, details: Boolean): Int =
        if (ready) Native.setContacts(handle, contacts, details) else -1

    fun setJapanese(on: Boolean): Frame = Frame.parse(Native.setJapanese(handle, on))

    fun setTraditional(on: Boolean): Frame = Frame.parse(Native.setTraditional(handle, on))

    fun space(): Frame = Frame.parse(Native.space(handle))

    /** 光标前是「用户名@」时，帧的候选是常见邮箱域名，选中上屏剩下的那截；别的情况是空帧。 */
    fun complete(beforeCursor: String): Frame = Frame.parse(Native.complete(handle, beforeCursor))

    /** 算式里按了 [c]：要交给 [push] 的字符（× ÷ 换成 Core 认的 * /）；不是算式字符为 null。按 Core 的规则，不要句柄。 */
    fun expressionChar(c: Char): Char? = Native.expressionChar(c).takeIf { it != '\u0000' }

    /** 光标前最后一个字是 [c] 时可能是一道算式的结尾（数字、右括号、等号），才值得 [complete]。 */
    fun mayEndCalculation(c: Char): Boolean = Native.mayEndCalculation(c)

    /**
     * 画最新一帧的候选条。返回的位图下次调用时会被改写（复用），只在这一帧里用；没装好或画不出来为 null。
     */
    fun renderStrip(highlighted: Int, dark: Boolean, visibleWidth: Int): StripImage? {
        if (!ready) return null
        val meta = Native.renderStrip(handle, highlighted, density, dark, visibleWidth)?.let(::JSONObject) ?: return null
        val width = meta.getInt("width")
        val height = meta.getInt("height")
        if (width <= 0 || height <= 0) return null
        val bytes = width * height * 4
        val buffer = stripBuffer?.takeIf { it.capacity() >= bytes }
            ?: ByteBuffer.allocateDirect(bytes).also { stripBuffer = it }
        if (!Native.copyStrip(handle, buffer)) return null
        buffer.position(0).limit(bytes)
        val bitmap = stripBitmap?.takeIf { it.allocationByteCount >= bytes }
            ?.apply { if (this.width != width || this.height != height) reconfigure(width, height, Bitmap.Config.ARGB_8888) }
            ?: Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { stripBitmap = it }
        bitmap.copyPixelsFromBuffer(buffer)
        buffer.clear()
        return StripImage.parse(meta, bitmap)
    }

    /** 候选条换主题与字号档（[textScale] 是候选字与译文一起的倍数）；没装好时记着，装好再交。 */
    fun setAppearance(theme: String, textScale: Float) {
        appearance = theme to textScale
        if (ready) Native.setAppearance(handle, theme, textScale)
    }

    fun reset() {
        if (ready) Native.reset(handle)
    }

    fun close() {
        closed = true
        live -= this
        if (ready) Native.destroy(handle)
        handle = 0
    }

    companion object {
        /** 进程里开着的引擎（输入法服务那一个；App 与输入法同进程）。只在主线程用。 */
        private val live = mutableSetOf<Engine>()

        fun userDir(context: Context) = File(context.filesDir, "user").apply { mkdirs() }

        /** 导出前把开着的引擎与 Rust 自绘键盘里还没落盘的学习数据写下（组句一并丢掉，导出时用户在 App 里）。主线程调。 */
        fun flushAll() {
            live.forEach(Engine::reset)
            RustKeyboardView.flushAll()
        }

        /**
         * 清空学习数据，返回删掉的文件数（-1 是出错）。引擎与 Rust 自绘键盘内存里的学习数据下次落盘会把删掉的写回去，
         * 所以先落盘卸下开着的引擎与键盘句柄、再删、再重新装配（装好之前按键原样上屏）。主线程调。
         */
        fun clearLearning(context: Context, habits: Boolean): Int {
            live.forEach(Engine::unload)
            RustKeyboardView.unloadAll()
            val removed = runCatching { Native.clearLearning(userDir(context).path, habits) }.getOrDefault(-1)
            live.forEach(Engine::load)
            RustKeyboardView.reloadAll()
            return removed
        }

        /** 导出数据要打包的文件：(压缩包里的名字, 文件)。 */
        fun learningFiles(context: Context): List<Pair<String, File>> {
            val json = runCatching { Native.learningFiles(userDir(context).path) }.getOrNull() ?: return emptyList()
            val array = org.json.JSONArray(json)
            return List(array.length()) { i ->
                array.getJSONObject(i).let { it.getString("name") to File(it.getString("path")) }
            }
        }
    }
}
