package top.wkbin.tianxuan.runtime

import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING

/** Discover explicitly identified projects below workspace containers without claiming ownership. */
internal object WorkspaceProjectIndex {
    const val METADATA = ".tianxuan-project.properties"
    private const val DISCOVERY_DEPTH = 3
    private const val MAX_PROBE_CHARS = 256 * 1024
    private const val MAX_METADATA_CHARS = 8192

    /** Remember each newly created directory, including parents of a nested import. */
    fun prepare(base: File, destination: File, created: MutableList<File>) {
        val root = base.canonicalFile.toPath()
        val target = destination.toPath()
        require(target != root && target.startsWith(root) && destination == destination.canonicalFile)
        var dir = base.canonicalFile
        for (segment in root.relativize(target)) {
            dir = dir.resolve(segment.toString())
            if (dir == destination || Files.notExists(dir.toPath(), NOFOLLOW_LINKS)) {
                require(dir.mkdir()) { "无法创建导入目录" }
                created += dir
            }
            require(Files.isDirectory(dir.toPath(), NOFOLLOW_LINKS) && dir.canonicalFile == dir) {
                "项目目录已改变"
            }
        }
    }

    fun rollbackEmptyDirectories(created: List<File>) {
        created.asReversed().forEach { dir ->
            // Never descend: a file concurrently written into a new directory is not ours.
            if (Files.isDirectory(dir.toPath(), NOFOLLOW_LINKS) && dir.canonicalFile == dir) dir.delete()
        }
    }

    fun write(directory: File, name: String, type: String, source: String) =
        writeMarker(directory, METADATA, "name=$name\ntype=$type\nsource=$source\nimportedAt=${System.currentTimeMillis()}\n")

    fun unlink(directory: File) =
        writeMarker(directory, WorkspaceArchive.UNLINKED, "unlinkedAt=${System.currentTimeMillis()}\n")

    private fun writeMarker(directory: File, marker: String, text: String) {
        val metadata = directory.resolve(marker).toPath()
        check(!Files.isSymbolicLink(metadata)) { "项目元数据不能为符号链接" }
        val pending = Files.createTempFile(directory.toPath(), ".tianxuan-project-", ".tmp")
        try {
            pending.toFile().writeText(text)
            Files.move(pending, metadata, ATOMIC_MOVE, REPLACE_EXISTING)
        } finally {
            Files.deleteIfExists(pending)
        }
    }

    /** Only peek into ordinary in-project files; a large build script is not a document to load whole. */
    fun probe(directory: File, file: File, maxChars: Int = MAX_PROBE_CHARS): String? = runCatching {
        if (!Files.isRegularFile(file.toPath(), NOFOLLOW_LINKS) ||
            !file.canonicalFile.toPath().startsWith(directory.canonicalFile.toPath())) return null
        Files.newInputStream(file.toPath(), NOFOLLOW_LINKS).bufferedReader().use { reader ->
            val chars = CharArray(minOf(maxChars, file.length().coerceIn(1L, maxChars.toLong()).toInt()))
            var n = 0
            while (n < chars.size) {
                val read = reader.read(chars, n, chars.size - n)
                if (read <= 0) break
                n += read
            }
            String(chars, 0, n)
        }
    }.getOrNull()

    fun field(directory: File, key: String): String? =
        probe(directory, directory.resolve(METADATA), MAX_METADATA_CHARS)
            ?.lineSequence()?.firstOrNull { it.startsWith("$key=") }?.substringAfter('=')?.trim()

    /** Legacy metadata has only type and source. A conflicting alias must never replace an existing record. */
    fun discover(
        root: File,
        registeredPaths: Set<String>,
        registeredNames: Set<String>,
        validName: (String) -> Boolean,
    ): Map<String, File> {
        val base = root.canonicalFile
        val additions = linkedMapOf<String, File>()
        val paths = registeredPaths.toMutableSet()
        val used = registeredNames.toMutableSet()
        fun add(dir: File, preferred: String?) {
            val name = sequenceOf(preferred, dir.name).filterNotNull().firstOrNull {
                it != "sdcard" && validName(it) && it !in used
            } ?: return
            if (paths.any { it.startsWith(dir.path + File.separator) }) return
            additions[name] = dir
            used += name
            paths += dir.path
        }
        // True means a child is or was a project: do not register the parent as a fresh
        // project after an interrupted import, an unlink or a conflicting alias.
        fun scan(parent: File, depth: Int): Boolean {
            var container = false
            for (dir in parent.listFiles().orEmpty().sortedBy { it.name }) {
                if (dir.name.startsWith('.') || dir.name == "sdcard" ||
                    !Files.isDirectory(dir.toPath(), NOFOLLOW_LINKS) ||
                    runCatching { dir.canonicalFile != dir }.getOrDefault(true)) continue
                if (dir.path in paths || Files.exists(dir.resolve(WorkspaceArchive.UNLINKED).toPath(), NOFOLLOW_LINKS) ||
                    WorkspaceArchive.hasPendingImport(dir)) {
                    container = true
                    continue
                }
                if (field(dir, "type") != null) {
                    container = true
                    add(dir, field(dir, "name"))
                } else if (depth < DISCOVERY_DEPTH && scan(dir, depth + 1)) {
                    container = true
                } else if (depth == 1) {
                    add(dir, null)
                }
            }
            return container
        }
        scan(base, 1)
        return additions
    }
}
