package top.wkbin.tianxuan.runtime.rootfs

import com.github.luben.zstd.ZstdInputStream
import java.io.BufferedInputStream
import java.io.DataInputStream
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.util.zip.GZIPInputStream
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.tukaani.xz.XZInputStream
import top.wkbin.tianxuan.runtime.DistributionCatalog
import top.wkbin.tianxuan.runtime.RuntimePathManager

/** Limits apply even when a document provider cannot report a size or MIME type. */
object RootfsImport {
    private const val MAX_ARCHIVE_BYTES = 8L * 1024 * 1024 * 1024
    private const val XZ_MEMORY_KIB = 96 * 1024
    private const val MAX_OS_RELEASE_BYTES = 64L * 1024

    suspend fun copyArchive(input: InputStream, output: OutputStream) {
        val buffer = ByteArray(64 * 1024)
        var remaining = MAX_ARCHIVE_BYTES
        while (true) {
            currentCoroutineContext().ensureActive()
            val count = input.read(buffer)
            if (count == -1) break
            require(count > 0) { "无法继续读取 RootFS 文件" }
            remaining -= count
            require(remaining >= 0) { "RootFS 归档超过 8 GiB 限制" }
            output.write(buffer, 0, count)
        }
    }

    /** Never call the update/restore path: an import creates a new installation only. */
    internal fun requireFreeSlot(paths: RuntimePathManager, id: String) {
        val roots = listOf(paths.baseDir, paths.distrosDir, paths.distroDir(id), paths.metadataDir(id), paths.homeDir(id))
        val reserved = listOf(
            paths.rootfsDir(id), paths.rootfsPreviousDir(id),
            paths.rootfsInstalledMarker(id), paths.rootfsUpdatePendingMarker(id),
        )
        require(roots.all { Files.notExists(it.toPath(), NOFOLLOW_LINKS) || Files.isDirectory(it.toPath(), NOFOLLOW_LINKS) } &&
            reserved.all { Files.notExists(it.toPath(), NOFOLLOW_LINKS) }) {
            "天玄中已有该发行版或待恢复的数据，未覆盖。请先检查已安装的环境。"
        }
    }

    internal suspend fun unpack(archive: File, staging: File, extractor: TarStreamExtractor): File {
        require(archive.length() in 6..MAX_ARCHIVE_BYTES) { LocalTarPolicy.NOT_TAR }
        BufferedInputStream(archive.inputStream()).use { raw ->
            raw.mark(6)
            val bytes = ByteArray(6)
            DataInputStream(raw).readFully(bytes)
            raw.reset()
            fun starts(vararg values: Int): Boolean =
                values.indices.all { (bytes[it].toInt() and 255) == values[it] }
            val stream = when {
                starts(0x1f, 0x8b) -> GZIPInputStream(raw)
                starts(0x28, 0xb5, 0x2f, 0xfd) -> ZstdInputStream(raw).setLongMax(27)
                starts(0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00) -> XZInputStream(raw, XZ_MEMORY_KIB)
                starts(0x50, 0x4b) -> error(LocalTarPolicy.NOT_TAR)
                else -> raw
            }
            stream.use { extractor.extractLocalRootfs(it, staging) }
        }
        // Accept the common single-folder archive without treating a link as the root.
        val children = staging.listFiles().orEmpty().filterNot { it.name == ".tianxuan" }
        val only = children.singleOrNull()
        val root = if (only != null && Files.isDirectory(only.toPath(), NOFOLLOW_LINKS)) only else staging
        if (root != staging) {
            // A wrapper moves the logical root. Never parse host metadata or recurse into a directory.
            LocalTarPolicy.hostMembers.forEach { name -> Files.deleteIfExists(root.toPath().resolve(name)) }
        }
        LocalTarPolicy.checkLinks(root.toPath())
        return root
    }

    /** A known family must match the selected tools and package manager; versions can differ. */
    internal fun checkDistribution(root: File, selected: String) {
        val release = listOf("etc/os-release", "usr/lib/os-release")
            .map { File(root, it) }.firstOrNull { it.isFile } ?: return // Validator reports missing files.
        require(release.length() <= MAX_OS_RELEASE_BYTES) { "RootFS 的 os-release 超出限制" }
        val id = release.useLines { lines ->
            lines.firstOrNull { it.startsWith("ID=") }?.substringAfter('=')?.trim()?.trim('"', '\'')?.lowercase()
        } ?: return
        val family = when (id) {
            "archarm", "archlinuxarm" -> "arch"
            "opensuse-tumbleweed", "opensuse-leap" -> "opensuse"
            else -> id
        }
        val distro = DistributionCatalog.supported.firstOrNull { it.id == family } ?: return
        require(distro.id == selected) { "归档中的发行版为 ${distro.displayName}，请选中对应的发行版再导入。" }
    }
}
