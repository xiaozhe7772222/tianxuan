package top.wkbin.tianxuan.runtime.rootfs

import java.io.IOException
import java.io.InputStream
import java.nio.file.FileVisitResult
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.SimpleFileVisitor
import java.nio.file.attribute.BasicFileAttributes

/** Additional checks for a local document. OCI whiteouts and installer packages use a different path. */
internal object LocalTarPolicy {
    const val NOT_TAR = "请选择 ARM64 RootFS 的 tar 归档，不支持 .img 磁盘镜像或 ZIP"
    private const val MAX_TRAILER = 16 * 1024 * 1024

    fun checkHeader(bytes: ByteArray) {
        val sum = bytes.indices.sumOf { i -> if (i in 148..155) 32L else bytes[i].toLong() and 255L }
        val stored = String(bytes, 148, 8, Charsets.US_ASCII).trim(' ', '\u0000').toLongOrNull(8)
        require(stored == sum) { NOT_TAR }
        val size = String(bytes, 124, 12, Charsets.US_ASCII).trim(' ', '\u0000').ifEmpty { "0" }.toLongOrNull(8)
        require(size != null && size in 0..(2L shl 30)) { "RootFS 归档条目长度无效或超过 2 GiB" }
    }

    // Read the rest to verify the compression footer. Tar permits zero record padding only.
    fun finish(input: InputStream) {
        val buffer = ByteArray(8192)
        var total = 0
        while (true) {
            val count = input.read(buffer)
            if (count == -1) break
            total += count
            if (count == 0 || total > MAX_TRAILER || (0 until count).any { buffer[it].toInt() != 0 }) {
                throw IOException("RootFS 归档尾部异常")
            }
        }
        require(total >= 512 && total % 512 == 0) { "RootFS 归档结束记录不完整" }
    }

    fun member(name: String): String {
        require(!name.startsWith('/') && '\u0000' !in name) { "RootFS 条目路径无效" }
        val components = name.split('/').filterNot { it.isEmpty() || it == "." }
        require(components.size <= 256 && ".." !in components) { "RootFS 条目不在导入目录内" }
        return components.joinToString("/")
    }

    // Only the exact host metadata members of a flat export. Do not consume their values.
    val hostMembers = setOf("container.config", "container.env")
    fun hostMetadata(name: String): Boolean = name in hostMembers

    fun checkParents(path: Path, root: Path) {
        require(path != root && path.startsWith(root)) { "RootFS 条目不在导入目录内" }
        var parent = path.parent
        while (parent != null && parent != root) {
            require(!Files.isSymbolicLink(parent)) { "RootFS 条目不能通过符号链接写入" }
            parent = parent.parent
        }
    }

    /** After removing a possible wrapper, relative links must still be guest-local. */
    fun checkLinks(root: Path) {
        Files.walkFileTree(root, object : SimpleFileVisitor<Path>() {
            override fun visitFile(path: Path, attrs: BasicFileAttributes): FileVisitResult {
                if (attrs.isSymbolicLink) {
                    val link = Files.readSymbolicLink(path)
                    require(!link.isAbsolute && link.normalize() == link &&
                        path.parent.resolve(link).normalize().startsWith(root)) {
                        "RootFS 符号链接指向导入目录之外或路径未规范化"
                    }
                }
                return FileVisitResult.CONTINUE
            }
        })
    }
}
