package top.wkbin.tianxuan.harness.knowledge

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

/** Read the user-selected SAF stream once. Never interpret a provider path, export it or retain a grant. */
suspend fun KnowledgeManager.importDocument(resolver: ContentResolver, uri: Uri): String = withContext(Dispatchers.IO) {
    require(uri.scheme == ContentResolver.SCHEME_CONTENT) { "请从系统文件选择器选择文档" }
    val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
        if (index >= 0 && cursor.moveToFirst()) cursor.getString(index) else null
    }?.substringAfterLast('/')?.substringAfterLast('\\')?.trim().orEmpty()
    require(name.length in 1..200 && !name.any { it.isISOControl() } &&
        name.substringAfterLast('.', "").lowercase() in setOf("txt", "md", "markdown")) {
        "请选择 UTF-8 编码的 TXT 或 Markdown 文件（名称不超过 200 字）"
    }
    val input = resolver.openInputStream(uri) ?: error("无法打开所选文档")
    val bytes = input.use { stream ->
        val buffer = ByteArray(8192)
        val out = ByteArrayOutputStream()
        while (true) {
            currentCoroutineContext().ensureActive()
            val n = stream.read(buffer)
            if (n < 0) break
            require(n > 0 && out.size() + n <= KnowledgeManager.MAX_BYTES) { "文档不能超过 1 MiB" }
            out.write(buffer, 0, n)
        }
        out.toByteArray()
    }
    val content = try {
        Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString().removePrefix("\uFEFF")
    } catch (_: CharacterCodingException) {
        throw IllegalArgumentException("文档不是有效 UTF-8 文本，请转换编码后重试")
    }
    require(content.none { it.isISOControl() && it !in "\r\n\t" }) { "不支持二进制文件，请选择纯文本" }
    addDocument(name, content, source = "import")
}
