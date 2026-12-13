package top.wkbin.tianxuan.runtime.rootfs

internal fun parsePax(bytes: ByteArray): Map<String, String> {
    // POSIX record lengths are in bytes; vendor xattrs may not even be valid UTF-8.
    val result = mutableMapOf<String, String>()
    var offset = 0
    while (offset < bytes.size) {
        var space = offset
        while (space < bytes.size && bytes[space] in 48..57) space++
        val length = String(bytes, offset, space - offset, Charsets.US_ASCII).toIntOrNull()
        require(length != null && length > space - offset + 2 && length <= bytes.size - offset &&
            bytes[space] == 32.toByte()) { "无效的 PAX 记录" }
        val end = offset + length
        require(bytes[end - 1] == 10.toByte()) { "PAX 记录已截断" }
        val record = String(bytes, space + 1, end - space - 2, Charsets.UTF_8)
        val key = record.substringBefore('=')
        if (key == "path" || key == "linkpath") result[key] = record.substringAfter('=')
        offset = end
    }
    return result
}
