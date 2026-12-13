// SPDX-License-Identifier: GPL-3.0
// TianXuan, 2026-12-13. Unsent files must not be visible in the shared Linux mount.
package top.wkbin.tianxuan.ui.chat

import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.util.UUID

/** Private staging per composer. Nothing in a published directory is ever swept. */
internal class DraftAttachmentStore(
    noBackup: File,
    private val mount: File,
    process: UUID = PROCESS,
) {
    private val root = File(noBackup, "chat-composer-staging-v1")
    private val active = File(root, process.toString())
    private val instance = UUID.randomUUID()

    private fun directory(owner: String): File {
        require(owner.isNotBlank())
        val opaque = UUID.nameUUIDFromBytes(("$instance:$owner").toByteArray())
        return File(active, opaque.toString())
    }

    /** IO dispatcher. The filename is a sanitized suffix, never a provider path. */
    fun allocate(owner: String, id: UUID, suffix: String): File {
        require(SUFFIX.matches(suffix))
        val directory = directory(owner)
        for (dir in listOf(root, active, directory, mount)) {
            dir.mkdirs()
            check(Files.isDirectory(dir.toPath(), NOFOLLOW_LINKS))
        }
        return File(directory, "${id}_$suffix")
    }

    /** IO dispatcher. Preview is never a generic viewer for host, guest or published paths. */
    fun isStaged(owner: String, id: UUID, file: File): Boolean {
        if (owner.isBlank()) return false
        val draft = directory(owner)
        return file.parentFile == draft && file.name.startsWith("${id}_") && isOwnedName(file.name) &&
            listOf(root, active, draft).all { Files.isDirectory(it.toPath(), NOFOLLOW_LINKS) } &&
            Files.isRegularFile(file.toPath(), NOFOLLOW_LINKS)
    }

    fun release(file: File) {
        val parent = file.parentFile ?: return
        if (parent.parentFile != active || !isUuid(parent.name) || !isOwnedName(file.name)) return
        if (Files.isDirectory(parent.toPath(), NOFOLLOW_LINKS) && Files.isRegularFile(file.toPath(), NOFOLLOW_LINKS)) {
            file.delete()
        }
    }

    /**
     * Commit one bounded (at most nine files) batch with a single local rename.
     * The ViewModel invokes this between owner validation and clearing the draft,
     * without suspending. A missing or unexpected file leaves the full draft intact.
     */
    fun publish(owner: String, files: List<File>): File? {
        if (owner.isBlank() || files.isEmpty()) return null
        val source = directory(owner)
        return try {
            if (!Files.isDirectory(source.toPath(), NOFOLLOW_LINKS) ||
                !Files.isDirectory(mount.toPath(), NOFOLLOW_LINKS)
            ) return null
            if (files.any { it.parentFile != source || !isOwnedName(it.name) ||
                !Files.isRegularFile(it.toPath(), NOFOLLOW_LINKS) }
            ) return null
            val expected = files.toSet()
            if (expected.size != files.size || source.listFiles()?.toSet() != expected) return null
            val published = File(mount, "chat-" + UUID.randomUUID())
            if (Files.exists(published.toPath(), NOFOLLOW_LINKS)) return null
            Files.move(source.toPath(), published.toPath(), ATOMIC_MOVE)
            published
        } catch (_: Exception) {
            null
        }
    }

    /** IO dispatcher. Only this app's known, process-dead staging layout is eligible. */
    fun cleanAbandoned() {
        if (!Files.isDirectory(root.toPath(), NOFOLLOW_LINKS)) return
        root.listFiles().orEmpty().forEach { run ->
            if (run == active || !isUuid(run.name) || !Files.isDirectory(run.toPath(), NOFOLLOW_LINKS)) return@forEach
            for (draft in run.listFiles().orEmpty()) {
                if (!isUuid(draft.name) || !Files.isDirectory(draft.toPath(), NOFOLLOW_LINKS)) continue
                for (file in draft.listFiles().orEmpty()) {
                    if (isOwnedName(file.name) && Files.isRegularFile(file.toPath(), NOFOLLOW_LINKS)) file.delete()
                }
                draft.delete() // empty only; never traverse unknown directories or links
            }
            run.delete()
        }
    }

    private fun isOwnedName(name: String) =
        name.length > 37 && name[36] == '_' && isUuid(name.take(36)) && SUFFIX.matches(name.substring(37))

    private fun isUuid(name: String) =
        name.length == 36 && runCatching { UUID.fromString(name).toString() == name }.getOrDefault(false)

    private companion object {
        val PROCESS: UUID = UUID.randomUUID()
        val SUFFIX = Regex("[a-zA-Z0-9._-]{1,160}")
    }
}
