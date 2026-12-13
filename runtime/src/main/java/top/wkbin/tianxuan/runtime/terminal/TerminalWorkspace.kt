package top.wkbin.tianxuan.runtime.terminal

import java.io.File
import top.wkbin.tianxuan.core.database.WorkspaceEntity

/** Workspace navigation sends a name, but tablet split view sends the exact Linux path. */
internal class TerminalWorkspace(
    private val workspaceRoot: File,
    private val sharedRoot: File,
) {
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
            require(relative.split('/').none { it.isBlank() || it == "." || it == ".." }) {
                "工作区路径无效"
            }
            val path = File(root, relative).absolutePath
            projects.singleOrNull { it.path == path }
        } else {
            projects.singleOrNull { it.name == request }
        } ?: error("项目不存在或已取消关联：$request")
        val stored = File(project.path)
        val actual = stored.canonicalFile
        // WorkspaceManager stores a canonical path. A later symlink swap is not a project rename.
        check(stored.isAbsolute && stored == actual && actual.isDirectory && actual.canRead()) {
            "工作区目录已变化或不可用：${project.name}"
        }
        val path = when {
            actual != home && actual.startsWith(home) -> "/workspace/${actual.relativeTo(home).invariantSeparatorsPath}"
            actual != shared && actual.startsWith(shared) -> "/sdcard/${actual.relativeTo(shared).invariantSeparatorsPath}"
            else -> error("工作区不在可关联的目录内")
        }
        check(!request.startsWith('/') || request == path) { "工作区路径已改变" }
        return path
    }

    /**
     * The host can read a shared project even when its mount is disabled, or a user mount
     * overlays it with a different folder. Validate the final PRoot argv, not just settings.
     */
    fun verifySharedMount(directory: String, arguments: Array<String>) {
        if (directory != "/sdcard" && !directory.startsWith("/sdcard/")) return
        var present = false
        val root = sharedRoot.canonicalFile
        val cwdIndex = arguments.indexOf("-w")
        check(cwdIndex > 0 && arguments.getOrNull(cwdIndex + 1) == directory) { "终端启动目录不匹配" }
        for (index in 1 until cwdIndex) {
            if (arguments[index - 1] != "-b") continue
            val binding = arguments[index]
            val guest = binding.substringAfter(':', "")
            if (guest != "/sdcard" && !guest.startsWith("/sdcard/")) continue
            if (directory != guest && !directory.startsWith("$guest/")) continue
            val mapped = File(binding.substringBefore(':')).canonicalFile
            val expected = File(root, guest.removePrefix("/sdcard").trimStart('/'))
            check(mapped == expected) { "共享存储挂载与项目目录不一致：$guest" }
            present = true
        }
        check(present) { "工作区目录未挂载，请检查共享存储设置：$directory" }
    }
}
