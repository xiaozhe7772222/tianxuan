package top.wkbin.tianxuan.runtime

import top.wkbin.tianxuan.core.common.files.SafeFileTree
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.nio.file.FileVisitResult
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.Path
import java.nio.file.SimpleFileVisitor
import java.nio.file.StandardOpenOption.CREATE_NEW
import java.nio.file.attribute.BasicFileAttributes
import java.util.zip.CRC32
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream

/**
 * TianXuan's archive contract, informed by TaiXu v1.18.0's WorkspaceArchiveExtractor.
 * A tagged project wrapper preserves even an empty project or a sole src/ directory.
 * Untagged repository ZIPs keep the existing single-wrapper import convention.
 */
internal object WorkspaceArchive {
    const val MAX_ENTRIES = 100_000
    const val MAX_ENTRY_BYTES = 1024L * 1024L * 1024L
    const val MAX_TOTAL_BYTES = 4L * MAX_ENTRY_BYTES
    const val UNLINKED = ".tianxuan-unlinked-project"
    private const val LEGACY_STAGE = ".tianxuan-import-staging"
    private const val STAGE_PREFIX = ".tianxuan-import-staging-"
    private const val FORMAT = "TianXuan workspace ZIP v1"
    private const val MAX_DEPTH = 128
    private const val MAX_PATH_BYTES = 4096
    private val drive = Regex("^[A-Za-z]:")
    private fun staging(name: String) = name == LEGACY_STAGE || name.startsWith(STAGE_PREFIX)

    fun hasPendingImport(directory: File): Boolean = directory.list()?.any(::staging) != false

    data class Limits(
        val entries: Int = MAX_ENTRIES,
        val perFile: Long = MAX_ENTRY_BYTES,
        val total: Long = MAX_TOTAL_BYTES,
        val compressed: Long = MAX_TOTAL_BYTES + 256L * 1024 * 1024,
    )

    private fun entryPath(raw: String): String {
        val name = raw.replace('\\', '/')
        require(!name.startsWith('/') && '\u0000' !in name && name.toByteArray().size <= MAX_PATH_BYTES) {
            "压缩包包含无效路径"
        }
        val parts = name.split('/').filter { it.isNotEmpty() && it != "." }
        require(parts.size <= MAX_DEPTH && parts.none { it == ".." } &&
            parts.none { staging(it) || drive.containsMatchIn(it) }) { "压缩包包含越界或过深的路径" }
        return parts.joinToString("/")
    }

    /** Stream to private storage first: a truncated ZIP without its central directory is not a project. */
    fun extract(
        input: InputStream,
        fileName: String,
        directory: File,
        limits: Limits = Limits(),
        checkActive: () -> Unit = {},
        onProgress: ((Int, Long) -> Unit)? = null,
    ): List<File> {
        var pending: File? = null
        val moved = mutableListOf<File>()
        try {
            var lastAt = 0L
            fun progress(count: Int, bytes: Long, force: Boolean = false) {
                if (onProgress == null) return
                val now = System.nanoTime()
                if (force || lastAt == 0L || now - lastAt >= 80_000_000L) {
                    lastAt = now
                    onProgress(count, bytes)
                }
            }
            val root = input.use { source ->
                require(fileName.endsWith(".zip", ignoreCase = true)) { "本地导入目前仅支持 ZIP 项目压缩包" }
                require(Files.isDirectory(directory.toPath(), NOFOLLOW_LINKS) && directory.list()?.isEmpty() == true) {
                    "导入目标必须是空目录"
                }
                val location = directory.canonicalFile
                val stage = Files.createTempDirectory(location.toPath(), STAGE_PREFIX).toFile()
                pending = stage
                File(stage, "source.zip").outputStream().buffered().use { out ->
                    copyBytes(source, out, checkActive) { size ->
                        require(size <= limits.compressed) { "项目压缩包过大" }
                        progress(0, size)
                    }
                }
                location
            }
            val stage = checkNotNull(pending)
            val archive = File(stage, "source.zip")
            val tree = File(stage, "tree").apply { check(mkdir()) { "无法创建导入暂存目录" } }
            checkActive()
            val tagged = ZipFile(archive).use { zip ->
                visit(zip, limits, checkActive, tree, ::progress)
                zip.comment == FORMAT
            }
            val roots = tree.children(tagged)
            val wrapper = roots.singleOrNull()?.takeIf { it.isDirectory }
            require(!tagged || wrapper != null) { "项目压缩包根目录无效" }
            val children = (wrapper ?: tree).children(tagged)
            require(tagged || children.isNotEmpty()) { "项目压缩包没有可导入的文件" }
            require(children.none { it.name == UNLINKED }) {
                "项目包含工作区保留路径"
            }
            checkActive()
            check(root.listFiles()?.all { it == stage } == true) { "导入目录已改变" }
            for (file in children) {
                checkActive()
                val dest = root.resolve(file.name)
                Files.move(file.toPath(), dest.toPath()) // no replacement, including dangling symlinks
                moved += dest
            }
            checkActive()
            SafeFileTree.delete(stage)
            return moved
        } catch (failure: Throwable) {
            moved.asReversed().forEach { file ->
                runCatching { SafeFileTree.delete(file) }.onFailure(failure::addSuppressed)
            }
            pending?.let { dir -> runCatching { SafeFileTree.delete(dir) }.onFailure(failure::addSuppressed) }
            throw failure
        }
    }

    private fun File.children(tagged: Boolean): List<File> =
        checkNotNull(listFiles()) { "无法读取项目目录" }.filterNot { !tagged && it.name == "__MACOSX" }

    /** With a null [tree], validate every entry in a sealed export without materializing a second tree. */
    private fun visit(
        zip: ZipFile,
        limits: Limits,
        checkActive: () -> Unit,
        tree: File? = null,
        progress: (Int, Long, Boolean) -> Unit = { _, _, _ -> },
    ) {
        require(zip.size() in 1..limits.entries) { "压缩包为空或文件数量过多" }
        val paths = HashSet<String>()
        var total = 0L
        var nameChars = 0L
        var count = 0
        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
        for (entry in zip.entries().asSequence()) {
            checkActive()
            count++
            nameChars += entry.name.length
            require(nameChars <= 8L * 1024 * 1024) { "压缩包路径总长度超限" }
            val name = entryPath(entry.name)
            val isDir = entry.isDirectory || entry.name.endsWith('\\')
            if (name.isEmpty() && isDir && entry.size == 0L) continue // conventional ./ entry
            require(name.isNotBlank() && paths.add(name)) { "压缩包包含空路径或重复路径" }
            require(entry.size in 0..limits.perFile && entry.size <= limits.total - total) { "压缩包文件过大" }
            val dest = tree?.resolve(name)
            if (dest != null) {
                require(dest.canonicalFile == dest && dest.toPath().startsWith(tree.toPath())) { "压缩包包含越界路径" }
            }
            if (isDir) {
                require(entry.size == 0L && entry.crc == 0L) { "目录不能包含文件数据" }
                if (dest != null) Files.createDirectories(dest.toPath())
            } else {
                val crc = CRC32()
                if (dest != null) Files.createDirectories(dest.parentFile!!.toPath())
                val bytes = zip.getInputStream(entry).use { source ->
                    dest?.let { Files.newOutputStream(it.toPath(), CREATE_NEW).buffered() }.use { out ->
                        copyBytes(source, out, checkActive, crc, buffer) { n ->
                            require(n <= entry.size && n <= limits.total - total) { "压缩包实际体积超限" }
                            progress(count, total + n, false)
                        }
                    }
                }
                require(bytes == entry.size && crc.value == entry.crc) { "项目压缩包校验失败" }
                total += bytes
            }
            progress(count, total, false)
        }
        progress(count, total, true)
    }

    /** Finish and integrity-check a private ZIP before creating the provider document. */
    fun stageExport(
        directory: File,
        projectName: String,
        cache: File,
        limits: Limits = Limits(),
        checkActive: () -> Unit = {},
    ): File {
        require(projectName.isNotBlank() && projectName == entryPath(projectName) && '/' !in projectName)
        require(Files.isDirectory(directory.toPath(), NOFOLLOW_LINKS))
        val root = directory.canonicalFile.toPath()
        require(!cache.canonicalFile.toPath().startsWith(root)) { "暂存目录不能位于项目中" }
        val archive = File.createTempFile("tianxuan-export-", ".zip", cache)
        try {
            ZipOutputStream(archive.outputStream().buffered()).use { zip ->
                zip.setComment(FORMAT)
                var count = 0
                var total = 0L
                val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                fun write(path: Path, attrs: BasicFileAttributes) {
                    checkActive()
                    require(++count <= limits.entries) { "项目文件数量过多" }
                    val relative = root.relativize(path).toString().replace(File.separatorChar, '/')
                    require('\\' !in relative) { "项目文件名包含不可移植的反斜杠" }
                    val name = if (path == root) projectName else "$projectName/$relative"
                    require(entryPath(name) == name) { "项目路径无效" }
                    zip.putNextEntry(ZipEntry(if (attrs.isDirectory) "$name/" else name).apply {
                        time = attrs.lastModifiedTime().toMillis()
                    })
                    if (attrs.isRegularFile) {
                        require(attrs.size() <= limits.perFile && attrs.size() <= limits.total - total) { "项目文件过大" }
                        val bytes = Files.newInputStream(path, NOFOLLOW_LINKS).use { source ->
                            copyBytes(source, zip, checkActive, buffer = buffer) { n ->
                                require(n <= attrs.size() && n <= limits.total - total) { "导出期间项目文件变化" }
                            }
                        }
                        require(bytes == attrs.size() && Files.getLastModifiedTime(path, NOFOLLOW_LINKS) ==
                            attrs.lastModifiedTime()) { "导出期间项目文件变化" }
                        total += bytes
                    }
                    zip.closeEntry()
                }
                fun excluded(path: Path): Boolean {
                    require(!staging(path.fileName.toString())) { "项目中存在未完成的导入，请先检查暂存目录" }
                    return path.parent == root && path.fileName.toString() == UNLINKED
                }
                Files.walkFileTree(root, object : SimpleFileVisitor<Path>() {
                    override fun preVisitDirectory(dir: Path, attrs: BasicFileAttributes): FileVisitResult {
                        if (excluded(dir)) return FileVisitResult.SKIP_SUBTREE
                        write(dir, attrs)
                        return FileVisitResult.CONTINUE
                    }
                    override fun visitFile(file: Path, attrs: BasicFileAttributes): FileVisitResult {
                        if (attrs.isRegularFile && !excluded(file)) write(file, attrs)
                        return FileVisitResult.CONTINUE
                    }
                })
            }
            check(archive.length() <= limits.compressed) { "项目压缩包过大" }
            ZipFile(archive).use { zip ->
                check(zip.comment == FORMAT)
                visit(zip, limits, checkActive)
            }
            return archive
        } catch (failure: Throwable) {
            archive.delete()
            throw failure
        }
    }

    fun publish(archive: File, output: OutputStream, checkActive: () -> Unit = {}) {
        output.buffered().use { target ->
            val size = archive.length()
            archive.inputStream().use { source ->
                val sent = copyBytes(source, target, checkActive) { n -> check(n <= size) }
                check(sent == size) { "导出文件不完整" }
            }
            checkActive()
        }
    }

    private inline fun copyBytes(
        source: InputStream,
        output: OutputStream?,
        checkActive: () -> Unit,
        crc: CRC32? = null,
        buffer: ByteArray = ByteArray(DEFAULT_BUFFER_SIZE),
        beforeWrite: (Long) -> Unit,
    ): Long {
        var bytes = 0L
        while (true) {
            checkActive()
            val read = source.read(buffer)
            if (read < 0) return bytes
            check(read > 0) { "无法继续读取文件" }
            bytes += read
            beforeWrite(bytes)
            crc?.update(buffer, 0, read)
            output?.write(buffer, 0, read)
        }
    }
}
