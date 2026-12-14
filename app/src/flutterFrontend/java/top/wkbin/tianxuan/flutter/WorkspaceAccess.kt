package top.wkbin.tianxuan.flutter

import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.attribute.BasicFileAttributes
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.core.common.result.AppResult
import top.wkbin.tianxuan.core.database.WorkspaceEntity
import top.wkbin.tianxuan.core.database.WorkspaceRepository
import top.wkbin.tianxuan.runtime.WorkspaceEditConflict
import top.wkbin.tianxuan.runtime.WorkspaceEditorLimit
import top.wkbin.tianxuan.runtime.WorkspaceFileItem
import top.wkbin.tianxuan.runtime.WorkspaceManager
import top.wkbin.tianxuan.runtime.WorkspaceProject
import top.wkbin.tianxuan.runtime.WorkspaceTextDocument

/** Registration and filesystem identity never cross the Android boundary. */
internal data class ProjectBinding(
    val project: WorkspaceProject,
    val entity: WorkspaceEntity,
    val rootKey: Any,
) {
    val shared get() = project.linuxPath.startsWith("/sdcard/")
    fun matches(other: ProjectBinding) = entity == other.entity && rootKey == other.rootKey
}

internal data class BoundNode(val item: WorkspaceFileItem, val key: Any)
internal data class BoundPage(val index: Int, val entries: List<BoundNode>, val hasNext: Boolean)

/** Reuse the Android project's storage service and optimistic editor, not a second filesystem. */
internal class WorkspaceAccess(
    private val manager: WorkspaceManager,
    private val repository: WorkspaceRepository,
    private val sharedReadable: () -> Boolean,
) {
    // listProjects() discovers AND registers directories. A UI refresh must not do that.
    fun registeredProjects() = manager.observeProjects().map { projects ->
        withContext(Dispatchers.IO) {
            val rows = repository.listAll().associateBy { it.name }
            projects.mapNotNull { project ->
                val row = rows[project.name] ?: return@mapNotNull null
                if (row.name == "sdcard" || row.path != project.path || row.ownsDirectory != project.ownsDirectory ||
                    (!project.linuxPath.startsWith("/workspace/") && !project.linuxPath.startsWith("/sdcard/"))
                ) return@mapNotNull null
                val key = fileKey(File(row.path), true) ?: return@mapNotNull null
                ProjectBinding(project, row, key)
            }
        }
    }

    suspend fun reload() = registeredProjects().first()

    private fun fileKey(file: File, directory: Boolean): Any? = try {
        if (file.canonicalFile != file) null
        else {
            val attrs = Files.readAttributes(file.toPath(), BasicFileAttributes::class.java, NOFOLLOW_LINKS)
            val expectedType = if (directory) attrs.isDirectory else attrs.isRegularFile
            if (expectedType) attrs.fileKey() else null
        }
    } catch (_: java.io.IOException) {
        null
    } catch (_: SecurityException) {
        null
    }

    private suspend fun checkProject(binding: ProjectBinding) = withContext(Dispatchers.IO) {
        if (binding.shared && !sharedReadable()) reject(WorkspaceIssue.ACCESS)
        if (repository.findByName(binding.entity.name) != binding.entity ||
            fileKey(File(binding.entity.path), true) != binding.rootKey
        ) reject(WorkspaceIssue.CHANGED)
    }

    /** Native peer authorization: listFiles also guards unlinked/pending-import registrations. */
    suspend fun authorize(binding: ProjectBinding): WorkspaceProject? = try {
        checkProject(binding)
        manager.listFiles(binding.project.name).unwrap(WorkspaceIssue.READ)
        checkProject(binding)
        binding.project
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        null
    }

    private fun verifyNode(binding: ProjectBinding, node: BoundNode) {
        val file = File(binding.entity.path, node.item.relativePath)
        if (fileKey(file, node.item.isDirectory) != node.key) reject(WorkspaceIssue.STALE)
    }

    suspend fun page(binding: ProjectBinding, folder: BoundNode?, requested: Int): BoundPage =
        withContext(Dispatchers.IO) {
            checkProject(binding)
            if (folder != null) verifyNode(binding, folder)
            val path = folder?.item?.relativePath.orEmpty()
            val prefix = if (path.isEmpty()) "" else "$path/"
            val files = manager.listFiles(binding.project.name, path).unwrap(WorkspaceIssue.READ)
            val index = requested.coerceIn(0, files.lastIndex.coerceAtLeast(0) / PAGE_SIZE)
            val start = index * PAGE_SIZE
            val end = minOf(files.size, start + PAGE_SIZE)
            val entries = files.subList(start, end).mapNotNull { item ->
                currentCoroutineContext().ensureActive()
                val name = item.name
                if (name.isEmpty() || name == "." || name == ".." || '/' in name || '\\' in name ||
                    name.any { it.isISOControl() } || item.relativePath != prefix + name
                ) return@mapNotNull null
                // Deliberately exclude aliases and special files, even when they point back inside.
                val key = fileKey(File(binding.entity.path, item.relativePath), item.isDirectory)
                key?.let { BoundNode(item, it) }
            }
            checkProject(binding)
            if (folder != null) verifyNode(binding, folder)
            BoundPage(index, entries, end < files.size)
        }

    suspend fun open(binding: ProjectBinding, node: BoundNode): WorkspaceTextDocument =
        withContext(Dispatchers.IO) {
            checkProject(binding)
            verifyNode(binding, node)
            val version = manager.openDocument(binding.project.name, node.item.relativePath)
                .unwrap(WorkspaceIssue.READ)
            checkProject(binding)
            verifyNode(binding, node)
            if ('\u0000' in version.text) reject(WorkspaceIssue.READ)
            version
        }

    suspend fun save(binding: ProjectBinding, version: WorkspaceTextDocument, text: String): WorkspaceTextDocument {
        checkProject(binding)
        if ('\u0000' in text) reject(WorkspaceIssue.WRITE)
        // Both locks, original bytes, fileKey, registration and atomic replacement remain in 0.47.
        val saved = version.save(text).unwrap(WorkspaceIssue.WRITE)
        checkProject(binding)
        return saved
    }

    private fun <T> AppResult<T>.unwrap(fallback: WorkspaceIssue): T = when (this) {
        is AppResult.Success -> data
        is AppResult.Failure -> when (error.cause) {
            is WorkspaceEditConflict -> reject(WorkspaceIssue.CONFLICT)
            is WorkspaceEditorLimit -> reject(WorkspaceIssue.LIMIT)
            else -> reject(fallback)
        }
    }

    private companion object {
        const val PAGE_SIZE = 128
    }
}
