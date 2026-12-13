package top.wkbin.tianxuan.runtime

import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.nio.file.attribute.BasicFileAttributes
import java.nio.file.attribute.PosixFileAttributeView
import java.nio.file.attribute.PosixFilePermission
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import top.wkbin.tianxuan.core.common.result.AppResult

/** An editor snapshot is not a file handle: each save revalidates the live project and file. */
interface WorkspaceTextDocument {
    val text: String
    suspend fun save(content: String): AppResult<WorkspaceTextDocument>
}

class WorkspaceEditConflict internal constructor() : IOException("文件或项目已变更，请先复制草稿，再重新打开文件。")

class WorkspaceEditorLimit internal constructor() : IOException("编辑器最多支持 4 MiB 的 UTF-8 文件。")

internal class WorkspaceTextVersion private constructor(
    val text: String,
    private val target: File,
    private val registration: Long?,
    private val fileKey: Any?,
) {
    companion object {
        fun open(file: File, registration: Long?): WorkspaceTextVersion {
            require(file == file.canonicalFile) { "请直接打开原文件进行编辑" }
            val attributes = attributes(file)
            val bytes = readBytes(file, attributes.size())
            if (attributes(file).fileKey() != attributes.fileKey()) throw WorkspaceEditConflict()
            val text = bytes.decodeToString(throwOnInvalidSequence = true)
            return WorkspaceTextVersion(text, file, registration, attributes.fileKey())
        }

        private fun attributes(file: File): BasicFileAttributes {
            val info = Files.readAttributes(file.toPath(), BasicFileAttributes::class.java, NOFOLLOW_LINKS)
            require(info.isRegularFile) { "只能编辑普通文件" }
            return info
        }

        // Preserve ordinary access bits, not special flags, timestamps or file ownership transfers.
        // On emulated storage mode changes may be unavailable. Never silently broaden the mode.
        private fun preserveAccess(file: File, temporary: File) {
            require(file.canWrite()) { "文件为只读，未保存" }
            val source = Files.getFileAttributeView(file.toPath(), PosixFileAttributeView::class.java, NOFOLLOW_LINKS)
            val staged = Files.getFileAttributeView(temporary.toPath(), PosixFileAttributeView::class.java, NOFOLLOW_LINKS)
            if (source == null || staged == null) {
                require(file.canExecute() == temporary.canExecute()) { "无法保留文件执行权限，未保存" }
                return
            }
            val original = source.readAttributes()
            require(original.permissions().any {
                it == PosixFilePermission.OWNER_WRITE || it == PosixFilePermission.GROUP_WRITE ||
                    it == PosixFilePermission.OTHERS_WRITE
            }) { "文件为只读，未保存" }
            val replacement = staged.readAttributes()
            require(original.owner() == replacement.owner() && original.group() == replacement.group()) {
                "无法保留文件所属用户或用户组，未保存"
            }
            if (replacement.permissions() != original.permissions()) {
                staged.setPermissions(original.permissions())
                check(staged.readAttributes().permissions() == original.permissions()) { "无法保留文件权限，未保存" }
            }
        }

        // A growing file must not defeat the editor's read limit.
        private fun readBytes(file: File, size: Long): ByteArray {
            if (size !in 0L..WorkspaceManager.MAX_FILE_READ_BYTES) throw WorkspaceEditorLimit()
            val bytes = ByteArray(size.toInt())
            DataInputStream(Files.newInputStream(file.toPath(), NOFOLLOW_LINKS)).use { input ->
                input.readFully(bytes)
                if (input.read() != -1) throw WorkspaceEditConflict()
            }
            return bytes
        }
    }

    /** The manager and service serialize their own writers; external writers remain optimistic. */
    suspend fun commit(file: File, createdAt: Long?, content: String): WorkspaceTextVersion {
        if (file != target || createdAt != registration || file.canonicalFile != target) throw WorkspaceEditConflict()
        currentCoroutineContext().ensureActive()
        if (content.length > WorkspaceManager.MAX_FILE_WRITE_CHARS) throw WorkspaceEditorLimit()
        val bytes = content.encodeToByteArray(throwOnInvalidSequence = true)
        if (bytes.size > WorkspaceManager.MAX_FILE_READ_BYTES) throw WorkspaceEditorLimit()
        val temporary = Files.createTempFile(target.parentFile!!.toPath(), ".tx-editor-", ".tmp").toFile()
        try {
            temporary.writeBytes(bytes)
            currentCoroutineContext().ensureActive()
            val staged = attributes(temporary)
            val current = attributes(target)
            if (current.fileKey() != fileKey || current.size() > WorkspaceManager.MAX_FILE_READ_BYTES ||
                !readBytes(target, current.size()).contentEquals(text.encodeToByteArray()) ||
                attributes(target).fileKey() != fileKey || target.canonicalFile != target
            ) throw WorkspaceEditConflict()
            preserveAccess(target, temporary)
            currentCoroutineContext().ensureActive()
            // No copy-over fallback: a failed replacement must leave the original untouched.
            Files.move(temporary.toPath(), target.toPath(), ATOMIC_MOVE, REPLACE_EXISTING)
            return WorkspaceTextVersion(content, target, registration, staged.fileKey())
        } finally {
            temporary.delete()
        }
    }
}
