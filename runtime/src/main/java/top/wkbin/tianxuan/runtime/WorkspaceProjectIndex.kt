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

    fun write(directory: File, name: String, type: String, source: String) {
        val metadata = directory.resolve(METADATA).toPath()
        check(!Files.isSymbolicLink(metadata)) { "项目元数据不能为符号链接" }
        val pending = Files.createTempFile(directory.toPath(), ".tianxuan-project-", ".tmp")
        try {
            pending.toFile().writeText("name=$name\ntype=$type\nsource=$source\nimportedAt=${System.currentTimeMillis()}\n")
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
        fun scan(parent: File, depth: Int) {
            for (dir in parent.listFiles().orEmpty().sortedBy { it.name }) {
                if (dir.name.startsWith('.') || dir.name == "sdcard" ||
                    !Files.isDirectory(dir.toPath(), NOFOLLOW_LINKS) ||
                    Files.exists(dir.resolve(WorkspaceArchive.UNLINKED).toPath(), NOFOLLOW_LINKS) ||
                    dir.path in paths || runCatching { dir.canonicalFile != dir }.getOrDefault(true)) continue
                if (field(dir, "type") != null) {
                    add(dir, field(dir, "name"))
                } else {
                    if (depth < DISCOVERY_DEPTH) scan(dir, depth + 1)
                    if (depth == 1) add(dir, null)
                }
            }
        }
        scan(base, 1)
        return additions
    }
}
