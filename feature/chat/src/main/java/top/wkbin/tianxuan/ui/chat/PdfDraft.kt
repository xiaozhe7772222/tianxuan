// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.os.ParcelFileDescriptor
import android.system.Os
import android.system.OsConstants
import java.io.File
import java.util.UUID
import kotlin.math.sqrt

/** In-memory capability from the picker, never a URI, model response, or published file. */
class PdfDraft internal constructor(
    private val store: DraftAttachmentStore,
    private val owner: String,
    private val id: UUID,
    private val file: File,
    private val bytes: Long,
) {
    internal fun matches(session: String, item: ChatAttachment): Boolean =
        session.isNotBlank() && session == owner && item.id == id.toString() && !item.isImage &&
            item.hostFilePath == file.absolutePath && item.guestFilePath == null && item.sizeBytes == bytes

    internal val tooLarge get() = bytes > PdfBounds.MAX_BYTES

    /** Only after an explicit tap, on IO. Never follow a substituted link or reopen the provider. */
    internal fun open(): ParcelFileDescriptor {
        require(bytes in 5..PdfBounds.MAX_BYTES && store.isStaged(owner, id, file))
        val flags = OsConstants.O_RDONLY or OsConstants.O_CLOEXEC or OsConstants.O_NOFOLLOW or OsConstants.O_NONBLOCK
        val fd = Os.open(file.absolutePath, flags, 0)
        try {
            val actual = Os.fstat(fd)
            require(OsConstants.S_ISREG(actual.st_mode) && actual.st_nlink == 1L && actual.st_size == bytes)
            return ParcelFileDescriptor.dup(fd)
        } finally {
            Os.close(fd)
        }
    }
}

/** Validate the same read-only descriptor that is transferred. Close on all exits, including cancellation. */
internal inline fun <T> ParcelFileDescriptor.usePdf(block: (ParcelFileDescriptor) -> T): T? = use {
    if (statSize !in 5..PdfBounds.MAX_BYTES) return@use null
    val magic = ByteArray(5)
    if (Os.pread(fileDescriptor, magic, 0, magic.size, 0) != magic.size ||
        !magic.contentEquals("%PDF-".toByteArray())
    ) return@use null
    block(it)
}

/** Fixed IPC envelope: no bitmap or arbitrary object is deserialized from the worker. */
internal object PdfBounds {
    const val MAX_BYTES = 32L * 1024 * 1024
    const val MAX_PAGES = 500
    const val MAX_EDGE = 1600
    const val MAX_PIXELS = 1600 * 1200
    const val BUFFER_BYTES = MAX_PIXELS * 4 // ARGB_8888
    const val MAX_POINTS = 14_400

    fun fit(pages: Int, width: Int, height: Int): PdfFrame {
        if (pages !in 1..MAX_PAGES || width !in 1..MAX_POINTS || height !in 1..MAX_POINTS) return PdfFrame.LIMIT
        val longest = maxOf(width, height)
        if (longest > minOf(width, height) * 16) return PdfFrame.LIMIT
        val scale = minOf(MAX_EDGE.toDouble() / longest, sqrt(MAX_PIXELS.toDouble() / (width * height)))
        return PdfFrame(pages, (width * scale).toInt(), (height * scale).toInt())
    }
}

internal data class PdfFrame(val pages: Int, val width: Int = 0, val height: Int = 0) {
    fun valid(index: Int): Boolean =
        pages in 1..PdfBounds.MAX_PAGES && index in 0 until pages &&
            width in 1..PdfBounds.MAX_EDGE && height in 1..PdfBounds.MAX_EDGE &&
            width * height <= PdfBounds.MAX_PIXELS && maxOf(width, height) <= minOf(width, height) * 16

    companion object {
        val INVALID = PdfFrame(-1)
        val LOCKED = PdfFrame(-2)
        val LIMIT = PdfFrame(-3)
        val UNAVAILABLE = PdfFrame(-4)
    }
}
