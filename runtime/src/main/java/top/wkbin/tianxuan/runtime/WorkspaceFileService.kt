package top.wkbin.tianxuan.runtime

import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.core.common.files.SafeFileTree
import top.wkbin.tianxuan.core.common.result.AppError
import top.wkbin.tianxuan.core.common.result.AppResult
import top.wkbin.tianxuan.core.common.result.ErrorCode
import top.wkbin.tianxuan.core.database.WorkspaceRepository

/** Boundary-safe file operations for a registered workspace. */
class WorkspaceFileService(
    private val pathManager: RuntimePathManager,
    private val workspaceRepository: WorkspaceRepository,
) {
    // Local and WebChat mutations share one writer lane. Document saves also hold the
    // manager's registration lock so a project cannot be rebound during the commit.
    private val writers = Mutex()

    internal suspend fun openDocument(
        project: String, path: String, registrations: Mutex,
    ): AppResult<WorkspaceTextDocument> = ioResult("读取文件失败") {
        val entry = resolve(project, path)
        Editor(project, path, registrations, WorkspaceTextVersion.open(entry.file, entry.createdAt))
    }

    private inner class Editor(
        val project: String, val path: String, val registrations: Mutex, val version: WorkspaceTextVersion,
    ) : WorkspaceTextDocument {
        override val text: String get() = version.text

        override suspend fun save(content: String): AppResult<WorkspaceTextDocument> = registrations.withLock {
            mutate("保存文件失败") {
                val target = try {
                    resolve(project, path)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    throw WorkspaceEditConflict()
                }
                Editor(project, path, registrations, version.commit(target.file, target.createdAt, content))
            }
        }
    }

    suspend fun listFiles(projectName: String, relativePath: String = ""): AppResult<List<WorkspaceFileItem>> = ioResult("读取文件列表失败") {
        val (root, directory) = resolve(projectName, relativePath)
        check(directory.isDirectory) { "不是目录：${displayPath(projectName, relativePath)}" }
        checkNotNull(directory.listFiles()) { "无法列出目录，请检查存储权限或重新关联工作区" }.map { file ->
            WorkspaceFileItem(
                name = file.name,
                relativePath = file.toRelativeString(root).replace(File.separatorChar, '/'),
                isDirectory = file.isDirectory,
                sizeBytes = if (file.isFile) file.length() else 0L,
                lastModified = file.lastModified(),
                extension = if (file.isFile) file.extension.lowercase() else "",
            )
        }.sortedWith(compareBy<WorkspaceFileItem> { !it.isDirectory }.thenBy { it.name.lowercase() })
    }

    suspend fun readFile(projectName: String, relativePath: String): AppResult<String> = ioResult("读取文件失败") {
        val file = resolve(projectName, relativePath).file
        check(file.isFile) { "不是文件：${displayPath(projectName, relativePath)}" }
        check(file.length() <= WorkspaceManager.MAX_FILE_READ_BYTES) {
            "文件过大（${file.length()} 字节，上限 ${WorkspaceManager.MAX_FILE_READ_BYTES / 1024 / 1024} MB）"
        }
        file.readText(Charsets.UTF_8)
    }

    suspend fun writeFile(projectName: String, relativePath: String, content: String): AppResult<Unit> = mutate("保存文件失败") {
        require(content.length <= WorkspaceManager.MAX_FILE_WRITE_CHARS) {
            "内容过长（${content.length} 字符，上限 ${WorkspaceManager.MAX_FILE_WRITE_CHARS}）"
        }
        val file = resolve(projectName, relativePath, allowMissing = true).file
        require(!file.isDirectory) { "目标是目录：${displayPath(projectName, relativePath)}" }
        file.parentFile?.mkdirs()
        val temporary = File(file.parentFile, ".${file.name}.tmp-${System.nanoTime()}")
        try {
            temporary.writeText(content, Charsets.UTF_8)
            if (!temporary.renameTo(file)) temporary.copyTo(file, overwrite = true)
        } finally {
            temporary.delete()
        }
    }

    suspend fun createFile(projectName: String, relativePath: String): AppResult<Unit> = mutate("创建文件失败") {
        val file = resolve(projectName, relativePath, allowMissing = true).file
        check(!file.exists()) { "文件已存在：${file.name}" }
        file.parentFile?.mkdirs()
        check(file.createNewFile()) { "无法创建文件" }
    }

    suspend fun createDirectory(projectName: String, relativePath: String): AppResult<Unit> = mutate("创建目录失败") {
        val directory = resolve(projectName, relativePath, allowMissing = true).file
        check(!directory.exists()) { "目录已存在：${directory.name}" }
        check(directory.mkdirs()) { "无法创建目录" }
    }

    suspend fun renameItem(projectName: String, oldRelativePath: String, newName: String): AppResult<Unit> = mutate("重命名失败") {
        val safeName = newName.trim()
        require(safeName.isNotBlank() && '/' !in safeName && '\\' !in safeName) { "新名称不合法" }
        val (root, file) = resolve(projectName, oldRelativePath)
        check(file.canonicalFile != root) { "不能通过此接口重命名工作区根目录" }
        val target = File(file.parentFile, safeName)
        check(!target.exists()) { "目标已存在：$safeName" }
        check(file.renameTo(target)) { "重命名失败" }
    }

    suspend fun deleteItem(projectName: String, relativePath: String): AppResult<Unit> = mutate("删除失败") {
        val (root, file) = resolve(projectName, relativePath)
        check(file.canonicalFile != root) { "不能通过此接口删除工作区根目录" }
        if (file.isDirectory) SafeFileTree.delete(file) else check(file.delete()) { "删除文件失败" }
    }

    private data class Root(val directory: File, val createdAt: Long?)
    private suspend fun projectRoot(projectName: String): Root {
        if (projectName == "sdcard") return Root(WorkspaceManager.SHARED_STORAGE_ROOT.canonicalFile.also {
            check(it.isDirectory && it.canRead()) { "共享存储不可用" }
        }, null)
        require(isValidProjectName(projectName)) { "项目名称无效：$projectName" }
        val entity = workspaceRepository.findByName(projectName) ?: error("项目不存在：$projectName")
        val root = File(entity.path).canonicalFile
        check(entity.path == root.path && root.isDirectory && root.canRead() &&
            linuxPathFor(root) !in setOf("/workspace", "/sdcard")) { "关联目录已改变或不可用：$projectName" }
        check(!Files.exists(root.resolve(WorkspaceArchive.UNLINKED).toPath(), NOFOLLOW_LINKS) &&
            !WorkspaceArchive.hasPendingImport(root)) { "项目正在导入或已取消关联：$projectName" }
        return Root(root, entity.createdAt)
    }

    // Listing, rename and delete must use the very same registration snapshot as resolution.
    private data class Entry(val root: File, val file: File, val createdAt: Long?)

    private suspend fun resolve(projectName: String, relativePath: String, allowMissing: Boolean = false): Entry {
        val (root, createdAt) = projectRoot(projectName)
        // An absolute path names the registered Linux directory, not necessarily the project alias.
        // Spaces are legal filename characters. Trimming here could target the wrong sibling.
        val relative = when {
            relativePath == "/" -> ""
            !relativePath.startsWith('/') -> relativePath
            else -> {
                val guest = linuxPathFor(root)
                require(relativePath == guest || relativePath.startsWith("$guest/")) { "路径与所选工作区不一致" }
                relativePath.removePrefix(guest)
            }
        }
        val segments = relative.split('/', '\\').filter { it.isNotEmpty() && it != "." }
        require(segments.none { it == ".." }) { "路径包含越界操作符 (..)" }
        val candidate = segments.fold(root) { parent, segment -> File(parent, segment) }
        val canonical = candidate.canonicalFile
        require(isInside(root, canonical)) { "路径越界：$relativePath" }
        if (!allowMissing) require(candidate.exists()) { "目标不存在：${displayPath(projectName, relativePath)}" }
        return Entry(root, candidate, createdAt)
    }

    private suspend fun displayPath(projectName: String, relativePath: String): String =
        if (projectName == "sdcard") "/sdcard/${relativePath.trimStart('/')}"
        else "${linuxPathFor(projectRoot(projectName).directory)}/${relativePath.trimStart('/')}"

    private fun linuxPathFor(directory: File): String {
        val canonical = directory.canonicalFile
        val internal = pathManager.workspaceDir.canonicalFile
        val shared = WorkspaceManager.SHARED_STORAGE_ROOT.canonicalFile
        return when {
            isInside(internal, canonical) -> "/workspace/${canonical.toRelativeString(internal).replace(File.separatorChar, '/')}"
            isInside(shared, canonical) -> "/sdcard/${canonical.toRelativeString(shared).replace(File.separatorChar, '/')}"
            else -> error("目录不在可关联空间内")
        }.trimEnd('/')
    }

    private fun isInside(root: File, candidate: File): Boolean =
        candidate == root || candidate.absolutePath.startsWith(root.absolutePath + File.separator)

    private fun isValidProjectName(name: String): Boolean = name.isNotEmpty() &&
        name.length <= WorkspaceManager.MAX_PROJECT_NAME_LENGTH && name.first().isLetterOrDigit() &&
        name.drop(1).all { it.isLetterOrDigit() || it == '.' || it == '_' || it == '-' }

    private suspend fun <T> mutate(fallback: String, block: suspend () -> T): AppResult<T> =
        ioResult(fallback) { writers.withLock { block() } }

    private suspend fun <T> ioResult(fallback: String, block: suspend () -> T): AppResult<T> = withContext(Dispatchers.IO) {
        try {
            AppResult.Success(block())
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (throwable: Exception) {
            AppResult.Failure(AppError(ErrorCode.IO, throwable.message ?: fallback, throwable))
        }
    }
}
