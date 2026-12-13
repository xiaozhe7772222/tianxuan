package top.wkbin.tianxuan.runtime.terminal

import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import top.wkbin.tianxuan.core.database.WorkspaceEntity
import top.wkbin.tianxuan.runtime.WorkspaceArchive

/** Workspace navigation sends a name, but tablet split view sends the exact Linux path. */
internal class TerminalWorkspace(
    private val workspaceRoot: File,
    private val sharedRoot: File,
) {
    private fun validRelative(path: String): Boolean =
        path.split('/').none { it.isBlank() || it == "." || it == ".." }

    fun resolve(request: String, projects: List<WorkspaceEntity>): String {
        require(request.isNotBlank() && '\u0000' !in request) { "工作区无效" }
        // Only an explicit absolute route grants the shared root. "sdcard" is a project name.
        if (request == "/sdcard") {
            check(sharedRoot.isDirectory && sharedRoot.canRead()) { "共享存储不可用" }
            return "/sdcard"
        }
        val home = workspaceRoot.canonicalFile
        val shared by lazy(LazyThreadSafetyMode.NONE) { sharedRoot.canonicalFile }
        val project = if (request.startsWith('/')) {
            val root = when {
                request.startsWith("/workspace/") -> home
                request.startsWith("/sdcard/") -> shared
                else -> error("工作区路径无效")
            }
            val relative = request.substringAfter('/', "").substringAfter('/')
            require(validRelative(relative)) {
                "工作区路径无效"
            }
            val path = File(root, relative).absolutePath
            projects.singleOrNull { it.path == path }
        } else {
            projects.singleOrNull { it.name == request }
        } ?: error("项目不存在或已取消关联：$request")
        check(projects.count { it.path == project.path } == 1) { "项目目录关联不唯一，请重新关联" }
        val stored = File(project.path)
        val actual = stored.canonicalFile
        // WorkspaceManager stores a canonical path. A later symlink swap is not a project rename.
        check(stored.isAbsolute && project.path == actual.path && actual.isDirectory && actual.canRead()) {
            "工作区目录已变化或不可用：${project.name}"
        }
        val path = when {
            actual != home && actual.startsWith(home) -> "/workspace/${actual.relativeTo(home).invariantSeparatorsPath}"
            actual != shared && actual.startsWith(shared) -> "/sdcard/${actual.relativeTo(shared).invariantSeparatorsPath}"
            else -> error("工作区不在可关联的目录内")
        }
        check(!request.startsWith('/') || request == path) { "工作区路径已改变" }
        check(validRelative(path.substringAfter('/', "").substringAfter('/'))) { "工作区路径无效" }
        // These directories must stay unavailable while registration and on-disk state disagree.
        check(!Files.exists(actual.resolve(WorkspaceArchive.UNLINKED).toPath(), NOFOLLOW_LINKS) &&
            !WorkspaceArchive.hasPendingImport(actual)) { "项目正在导入或已取消关联：${project.name}" }
        return path
    }

    /**
     * Check the PRoot arguments actually handed to the PTY, not the user's settings.
     * A parent binding must reach the selected folder and a nested overlay must not
     * substitute another folder within a project. A plain /root console has no project.
     */
    fun verifyProjectMount(directory: String, arguments: Array<String>) {
        if (directory == "/root") return
        val guestRoot = when {
            directory.startsWith("/workspace/") -> "/workspace"
            directory == "/sdcard" || directory.startsWith("/sdcard/") -> "/sdcard"
            else -> error("终端工作区无效")
        }
        val root = (if (guestRoot == "/workspace") workspaceRoot else sharedRoot).canonicalFile
        fun hostPath(guest: String) = File(root, guest.removePrefix(guestRoot).trimStart('/'))
        check(directory == guestRoot || validRelative(directory.removePrefix("$guestRoot/"))) { "终端工作区无效" }
        val project = hostPath(directory)
        check(project.canonicalFile == project && project.isDirectory && project.canRead()) {
            "工作区目录已变化或不可用：$directory"
        }
        val cwdIndex = arguments.indexOf("-w")
        check(cwdIndex > 0 && arguments.getOrNull(cwdIndex + 1) == directory) { "终端启动目录不匹配" }
        var covered = false
        for (index in 1 until cwdIndex) {
            if (arguments[index - 1] != "-b") continue
            val binding = arguments[index]
            // A PRoot target ending in ! has special link semantics; never treat it as a sibling.
            val raw = binding.substringAfter(':', binding)
            val guest = raw.removeSuffix("!")
            if (guest != guestRoot && !guest.startsWith("$guestRoot/")) continue
            val parent = directory == guest || directory.startsWith("$guest/")
            if (!parent && (directory == guestRoot || !guest.startsWith("$directory/"))) continue
            val mapped = File(binding.substringBefore(':'))
            check(guest == raw && mapped.isAbsolute && mapped.canonicalFile == hostPath(guest) &&
                mapped.isDirectory && mapped.canRead()) {
                "工作区挂载与项目目录不一致：$guest"
            }
            if (parent) covered = true
        }
        check(covered) { "工作区目录未挂载，请检查存储设置：$directory" }
    }
}
