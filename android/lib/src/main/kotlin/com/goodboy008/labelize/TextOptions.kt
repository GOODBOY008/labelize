package com.goodboy008.labelize

/** Text handling for one render. Locale, strict checks and custom fonts require Unicode mode. */
data class TextOptions @JvmOverloads constructor(
    val textMode: String = "printer",
    val locale: String? = null,
    val strictGlyphs: Boolean = false,
    val fonts: FontRegistry? = null,
)

/** Ordered fonts for a single application or tenant. No native handles need closing. */
class FontRegistry {
    private var entries = emptyList<Font>()

    /** Validate and copy a font before adding it to this registry. Failed additions leave it unchanged. */
    @Synchronized
    @JvmOverloads
    fun registerBytes(id: String, bytes: ByteArray, locales: List<String> = emptyList()): FontRegistry {
        if (bytes.size > 16 * 1024 * 1024) {
            throw LabelizeException(Labelize.STAGE_PARSE, "font $id exceeds 16 MiB")
        }
        val next = entries + Font(id, bytes.copyOf(), locales.toTypedArray())
        Labelize.validateFonts(next)
        entries = next
        return this
    }

    @Synchronized
    internal fun snapshot(): List<Font> = entries

    internal class Font(val id: String, val data: ByteArray, val locales: Array<String>)
}
