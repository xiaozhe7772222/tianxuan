package top.wkbin.tianxuan.core.common.text

/**
 * 返回不超过 [maxChars] 的安全前缀结束下标，避免将 UTF-16 代理对切出孤立代理字符。
 */
fun safePrefixEnd(text: String, maxChars: Int): Int {
    val end = maxChars.coerceIn(0, text.length)
    return if (end in 1 until text.length && text[end - 1].isHighSurrogate() && text[end].isLowSurrogate()) {
        end - 1
    } else {
        end
    }
}

/**
 * 返回最多截取末尾 [maxChars] 的安全后缀起始下标，避免从代理对低位开始截取。
 */
fun safeSuffixStart(text: String, maxChars: Int): Int {
    val start = (text.length - maxChars.coerceAtLeast(0)).coerceIn(0, text.length)
    return if (start in 1 until text.length && text[start].isLowSurrogate() && text[start - 1].isHighSurrogate()) {
        start + 1
    } else {
        start
    }
}

fun String.safeTake(maxChars: Int): String = substring(0, safePrefixEnd(this, maxChars))

fun String.safeTakeLast(maxChars: Int): String = substring(safeSuffixStart(this, maxChars))
