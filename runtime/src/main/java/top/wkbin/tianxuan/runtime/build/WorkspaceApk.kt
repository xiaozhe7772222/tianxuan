package top.wkbin.tianxuan.runtime.build

import java.io.File
import java.io.OutputStream
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.nio.file.StandardOpenOption.TRUNCATE_EXISTING
import java.security.MessageDigest

/** Stream the exact bytes used for identity; do not rely on mtime or compressed ZIP metadata. */
internal fun File.apkDigest(
    checkActive: () -> Unit,
    output: OutputStream? = null,
    progress: (Long, Long) -> Unit = { _, _ -> },
): String {
    checkActive()
    val size = length()
    check(size > 0L && canonicalFile == this && Files.isRegularFile(toPath(), NOFOLLOW_LINKS)) {
        "APK 产物路径已变化"
    }
    val hash = MessageDigest.getInstance("SHA-256")
    Files.newInputStream(toPath(), NOFOLLOW_LINKS).use { input ->
        val buffer = ByteArray(64 * 1024)
        var total = 0L
        while (true) {
            checkActive()
            val length = input.read(buffer)
            if (length < 0) break
            total += length
            check(total <= size) { "读取时 APK 产物已变化" }
            hash.update(buffer, 0, length)
            output?.write(buffer, 0, length)
            if (output != null) progress(total, size)
        }
        check(total == size && total == length()) { "APK 产物大小已变化" }
    }
    return hash.digest().joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }
}

/** Private, content-bound staging keeps verification and installation away from public Download. */
internal class WorkspaceApk(val file: File, private val digest: String) {
    private fun copyVerified(
        target: File,
        checkActive: () -> Unit,
        progress: (Long, Long) -> Unit = { _, _ -> },
    ) {
        val written = Files.newOutputStream(target.toPath(), TRUNCATE_EXISTING, NOFOLLOW_LINKS).use { stream ->
            file.apkDigest(checkActive, stream, progress)
        }
        checkActive()
        check(written == digest && target.length() == file.length()) { "APK 产物在复制时发生变化，请重新构建" }
    }

    suspend fun <T> withPrivateCopy(
        cache: File,
        checkActive: () -> Unit,
        block: suspend (WorkspaceApk) -> T,
    ): T {
        val privateCopy = File.createTempFile("workspace-build-", ".apk", cache.canonicalFile)
        try {
            copyVerified(privateCopy, checkActive)
            return block(WorkspaceApk(privateCopy, digest))
        } finally {
            privateCopy.delete()
        }
    }

    fun publish(
        downloads: File,
        projectName: String,
        checkActive: () -> Unit,
        progress: (Long, Long) -> Unit,
    ): File {
        require(projectName.isNotBlank() && projectName.none { it in "/\\\u0000" || it.isISOControl() }) {
            "APK 导出文件名无效"
        }
        val directory = downloads.canonicalFile
        check(directory.isDirectory || directory.mkdirs()) { "无法访问手机 Download 目录" }
        val temporary = File.createTempFile(".tx-build-", ".part", directory)
        try {
            copyVerified(temporary, checkActive, progress)
            val target = File(directory, "$projectName.apk")
            checkActive()
            val exported = try {
                check(!target.isDirectory && !Files.isSymbolicLink(target.toPath())) { "APK 导出目标不是普通文件" }
                Files.move(temporary.toPath(), target.toPath(), REPLACE_EXISTING)
            } catch (_: java.io.IOException) {
                // Scoped storage may protect an older build. Never replace a second file by accident.
                Files.move(temporary.toPath(), directory.resolve("$projectName-${System.currentTimeMillis()}.apk").toPath())
            }.toFile()
            check(exported.isFile && exported.length() == file.length()) { "APK 导出不完整" }
            return exported
        } finally {
            temporary.delete()
        }
    }
}
