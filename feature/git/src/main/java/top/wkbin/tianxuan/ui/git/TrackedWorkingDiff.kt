package top.wkbin.tianxuan.ui.git

import java.io.ByteArrayOutputStream
import java.io.IOException
import org.eclipse.jgit.diff.DiffEntry
import org.eclipse.jgit.diff.DiffFormatter
import org.eclipse.jgit.dircache.DirCacheIterator
import org.eclipse.jgit.lib.Constants
import org.eclipse.jgit.lib.FileMode
import org.eclipse.jgit.lib.Repository
import org.eclipse.jgit.treewalk.CanonicalTreeParser
import org.eclipse.jgit.treewalk.EmptyTreeIterator
import org.eclipse.jgit.treewalk.FileTreeIterator

private const val FILE_CHARS = 1500
private const val FILE_BYTES = (FILE_CHARS + 1) * 4

/** Limit retained UTF-8 bytes while formatting, not after allocating the entire patch. */
private class PreviewBuffer : ByteArrayOutputStream(FILE_BYTES) {
    override fun write(b: Int) {
        if (size() < FILE_BYTES) super.write(b)
    }

    override fun write(bytes: ByteArray, offset: Int, length: Int) {
        super.write(bytes, offset, minOf(length, FILE_BYTES - size()))
    }
}

private fun String.preview(limit: Int) = take(limit).trimEnd { it.isHighSurrogate() }

/**
 * Preview HEAD→index if anything is staged, including in an unborn repository. Only when the
 * index is clean and the caller explicitly requests a local worktree preview, show index→worktree changes. Use the same formatter for scan and format:
 * a worktree blob need not be a Git object. Never include untracked paths or follow symlinks.
 */
internal fun formatCommitPreview(repo: Repository, maxTotalChars: Int, stagedOnly: Boolean = true): String {
    if (maxTotalChars <= 0) return ""
    val index = repo.readDirCache()
    if (index.hasUnmergedPaths()) return ""
    val head = repo.resolve(Constants.HEAD + "^{tree}")?.let { tree ->
        CanonicalTreeParser().apply { repo.newObjectReader().use { reset(it, tree) } }
    } ?: EmptyTreeIterator()
    val output = PreviewBuffer()
    val summary = StringBuilder()
    val allowed = setOf(FileMode.REGULAR_FILE, FileMode.EXECUTABLE_FILE, FileMode.MISSING)
    DiffFormatter(output).use { formatter ->
        formatter.setRepository(repo)
        formatter.setDetectRenames(false)
        formatter.setBinaryFileThreshold(1024 * 1024)
        val staged = formatter.scan(head, DirCacheIterator(index))
        val entries = staged.ifEmpty {
            if (stagedOnly) return ""
            formatter.scan(DirCacheIterator(index), FileTreeIterator(repo))
        }
            .filter { entry ->
                entry.oldMode in allowed && entry.newMode in allowed &&
                    (staged.isNotEmpty() || entry.oldMode != FileMode.MISSING)
            }
        if (entries.isEmpty()) return ""
        summary.append(if (staged.isEmpty()) "未暂存改动：\n" else "已暂存改动：\n")
        for (entry in entries) {
            if (summary.length >= minOf(maxTotalChars / 3, 2048)) break
            val type = when (entry.changeType) {
                DiffEntry.ChangeType.ADD -> "新增"
                DiffEntry.ChangeType.DELETE -> "删除"
                else -> "修改"
            }
            val path = if (entry.changeType == DiffEntry.ChangeType.DELETE) entry.oldPath else entry.newPath
            summary.append("- [").append(type).append("] ")
                .append(path.preview(256).replace('\n', ' ').replace('\r', ' ')).append('\n')
        }
        summary.append("\ndiff：\n")
        for (entry in entries) {
            if (summary.length >= maxTotalChars) break
            output.reset()
            try {
                formatter.format(entry)
            } catch (_: IOException) {
                // The file might have disappeared since scan. Keep earlier previews.
                summary.append("（无法读取该文件的 diff）\n")
                continue
            }
            val text = output.toString("UTF-8")
            summary.append(text.preview(FILE_CHARS))
            if (text.length > FILE_CHARS) summary.append("\n…（该文件 diff 已截断）\n")
        }
    }
    return summary.toString().preview(maxTotalChars)
}
