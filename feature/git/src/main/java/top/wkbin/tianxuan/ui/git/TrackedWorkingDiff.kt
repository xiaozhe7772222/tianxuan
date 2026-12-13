package top.wkbin.tianxuan.ui.git

import java.io.ByteArrayOutputStream
import java.io.IOException
import org.eclipse.jgit.diff.DiffFormatter
import org.eclipse.jgit.dircache.DirCacheIterator
import org.eclipse.jgit.lib.FileMode
import org.eclipse.jgit.lib.Repository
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

/**
 * Scan and format on the same formatter. Worktree blobs need not be Git objects, so passing an
 * entry from git.diff() to a fresh formatter silently lost edits. Do not expand the preview to
 * untracked/ignored files, symlinks or submodules.
 */
internal fun formatTrackedWorkingDiff(repo: Repository, maxTotalChars: Int): String {
    if (maxTotalChars <= 0) return ""
    val output = PreviewBuffer()
    val summary = StringBuilder()
    val regular = setOf(FileMode.REGULAR_FILE, FileMode.EXECUTABLE_FILE)
    DiffFormatter(output).use { formatter ->
        formatter.setRepository(repo)
        formatter.setDetectRenames(false)
        formatter.setBinaryFileThreshold(1024 * 1024)
        val entries = formatter.scan(DirCacheIterator(repo.readDirCache()), FileTreeIterator(repo))
        for (entry in entries) {
            if (summary.length >= maxTotalChars) break
            if (entry.oldMode !in regular || (entry.newMode !in regular && entry.newMode != FileMode.MISSING)) continue
            output.reset()
            try {
                formatter.format(entry)
            } catch (_: IOException) {
                // The file might have disappeared since scan. Keep earlier previews.
                summary.append("（无法读取该文件的 diff）\n")
                continue
            }
            val text = output.toString("UTF-8")
            summary.append(text.take(FILE_CHARS).trimEnd { it.isHighSurrogate() })
            if (text.length > FILE_CHARS) summary.append("\n…（该文件 diff 已截断）\n")
        }
    }
    return summary.toString().take(maxTotalChars).trimEnd { it.isHighSurrogate() }
}
