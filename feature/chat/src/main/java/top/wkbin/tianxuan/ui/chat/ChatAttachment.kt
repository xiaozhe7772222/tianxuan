package top.wkbin.tianxuan.ui.chat

import android.content.Context
import android.net.Uri
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.util.Base64
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import androidx.compose.foundation.layout.widthIn
import android.provider.OpenableColumns
import top.wkbin.tianxuan.core.common.files.BoundedStreamCopy
import top.wkbin.tianxuan.core.common.text.safeTakeLast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import java.io.File
import java.util.Locale
import java.util.UUID

/**
 * 用户选取的图片或附件元数据
 */
data class ChatAttachment(
    val id: String = UUID.randomUUID().toString(),
    val name: String,
    val isImage: Boolean,
    val sizeBytes: Long,
    val uri: Uri,
    val hostFilePath: String? = null,
    val guestFilePath: String? = null,
    val base64DataUrl: String? = null,
) {
    val localFilePath: String get() = guestFilePath ?: hostFilePath.orEmpty()
}

object AttachmentHelper {
    /** Use the provider only for metadata and a granted content stream, never for a path. */
    internal suspend fun processUri(
        context: Context, uri: Uri, isImage: Boolean, limit: Long, owner: String, store: DraftAttachmentStore,
    ): ChatAttachment? {
        if (uri.scheme != "content") return null
        val resolver = context.contentResolver
        val cancellation = currentCoroutineContext()
        cancellation.ensureActive()
        var name = if (isImage) "image.jpg" else "attachment"
        var declared = 0L
        try {
            val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
            resolver.query(uri, columns, null, null, null)?.use { cursor ->
                if (!cursor.moveToFirst()) return@use
                val n = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                val b = cursor.getColumnIndex(OpenableColumns.SIZE)
                if (n >= 0) name = cursor.getString(n) ?: name
                if (b >= 0 && !cursor.isNull(b)) declared = cursor.getLong(b)
            }
        } catch (cancelled: kotlinx.coroutines.CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // Metadata is optional. The actual input stream remains strictly bounded.
        }
        if (declared > limit) throw top.wkbin.tianxuan.core.common.files.PayloadTooLargeException(limit, declared)
        name = name.safeTakeLast(160).filterNot { it.isISOControl() }.ifBlank { "attachment" }
        val suffix = name.replace(Regex("[^a-zA-Z0-9._-]"), "_")
        val id = UUID.randomUUID()
        val file = store.allocate(owner, id, suffix)
        var ready = false
        try {
            resolver.openInputStream(uri)?.use { input ->
                BoundedStreamCopy.copyToFile(input, file, maxBytes = limit, onProgress = { cancellation.ensureActive() })
            } ?: return null
            cancellation.ensureActive()
            val payload = if (isImage) encodeImage(file) ?: return null else null
            cancellation.ensureActive()
            val result = ChatAttachment(
                id = id.toString(), name = name, isImage = isImage, sizeBytes = file.length(), uri = uri,
                hostFilePath = file.absolutePath, base64DataUrl = payload,
            )
            ready = true
            return result
        } finally {
            if (!ready) file.delete()
        }
    }

    /** ImageDecoder applies camera EXIF orientation before encoding. Reject undecodable
     * inputs rather than silently relabeling their original bytes as a JPEG. */
    private fun encodeImage(file: File): String? {
        val bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, info, _ ->
            val width = info.size.width
            val height = info.size.height
            require(width > 0 && height > 0)
            val edge = maxOf(width, height)
            if (edge > 1280) {
                decoder.setTargetSize(
                    (width * 1280L / edge).toInt().coerceAtLeast(1),
                    (height * 1280L / edge).toInt().coerceAtLeast(1),
                )
            }
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
        return try {
            val output = ByteArrayOutputStream()
            if (!bitmap.compress(Bitmap.CompressFormat.JPEG, 80, output)) return null
            "data:image/jpeg;base64," + Base64.encodeToString(output.toByteArray(), Base64.NO_WRAP)
        } finally {
            bitmap.recycle()
        }
    }

    internal fun publish(
        store: DraftAttachmentStore, owner: String, files: List<ChatAttachment>,
    ): List<ChatAttachment>? {
        if (files.isEmpty()) return files
        val sources = files.map { File(it.hostFilePath ?: return null) }
        val batch = store.publish(owner, sources) ?: return null
        return files.mapIndexed { i, file ->
            val target = File(batch, sources[i].name)
            file.copy(hostFilePath = target.absolutePath, guestFilePath = "/attachments/${batch.name}/${target.name}")
        }
    }

    internal fun release(store: DraftAttachmentStore, item: ChatAttachment) {
        item.hostFilePath?.let { store.release(File(it)) }
    }

    fun formatFileSize(bytes: Long): String {
        return when {
            bytes < 1024 -> "$bytes B"
            bytes < 1024 * 1024 -> "${bytes / 1024} KB"
            else -> String.format(Locale.US, "%.1f MB", bytes / (1024.0 * 1024.0))
        }
    }
}

/**
 * 待发送附件预览栏
 */
@Composable
fun AttachmentPreviewRow(
    attachments: List<ChatAttachment>,
    onRemove: (ChatAttachment) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (attachments.isEmpty()) return

    LazyRow(
        modifier = modifier.fillMaxWidth().padding(bottom = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(attachments, key = { it.id }) { item ->
            Surface(
                shape = RoundedCornerShape(10.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                border = androidx.compose.foundation.BorderStroke(
                    0.8.dp,
                    MaterialTheme.colorScheme.primary.copy(alpha = 0.35f),
                ),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(24.dp)
                            .clip(CircleShape)
                            .background(
                                if (item.isImage) Color(0xFF3B82F6).copy(alpha = 0.15f)
                                else Color(0xFF10B981).copy(alpha = 0.15f),
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        RuntimeIcon(
                            name = if (item.isImage) RuntimeIconName.Image else RuntimeIconName.Attach,
                            modifier = Modifier.size(13.dp),
                            tint = if (item.isImage) Color(0xFF3B82F6) else Color(0xFF10B981),
                        )
                    }

                    Column(modifier = Modifier.widthIn(max = 172.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = item.name,
                            style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Medium),
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = AttachmentHelper.formatFileSize(item.sizeBytes),
                            style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.sp),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }

                    val removeLabel = stringResource(R.string.chat_remove_attachment)
                    Box(
                        modifier = Modifier
                            .minimumInteractiveComponentSize()
                            .clickable { onRemove(item) }
                            .semantics { contentDescription = removeLabel },
                        contentAlignment = Alignment.Center,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(18.dp)
                                .clip(CircleShape)
                                .background(MaterialTheme.colorScheme.surfaceContainerHighest),
                            contentAlignment = Alignment.Center,
                        ) {
                            RuntimeIcon(
                                name = RuntimeIconName.Close,
                                modifier = Modifier.size(10.dp),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
    }
}
