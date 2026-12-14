package top.wkbin.tianxuan.flutter

import androidx.lifecycle.LifecycleOwner
import io.flutter.embedding.engine.FlutterEngine
import top.wkbin.tianxuan.ui.git.GitManager
import top.wkbin.tianxuan.ui.git.GitNotARepoException

/** Only the selected project's JGit status and the existing HEAD → index preview. */
class GitBridge private constructor(private val channel: ProjectReadChannel) : AutoCloseable {
    override fun close() = channel.close()

    companion object {
        fun attach(
            engine: FlutterEngine,
            workspaceBridge: WorkspaceBridge,
            gitManager: GitManager,
            lifecycleOwner: LifecycleOwner,
        ) = GitBridge(ProjectReadChannel(engine, "git", "readChanges", workspaceBridge, lifecycleOwner) { project ->
            readGitChanges(gitManager, project.path)
        })
    }
}

internal suspend fun readGitChanges(gitManager: GitManager, path: String): LocalRead {
    try {
        val changes = gitManager.listChanges(path)
        // GitManager merges two states of one path. Do not call a conflict staged,
        // or present the bounded summary as a per-file diff.
        val hasIndex = changes.any { it.staged } && changes.none { it.changeType == GitManager.ChangeType.CONFLICT }
        val preview = if (hasIndex) gitManager.buildStagedDiffSummary(path, 8000) else ""
        return encodeChanges(changes, preview)
    } catch (_: GitNotARepoException) {
        throw LocalReadFailure("not_repository")
    }
}

internal fun encodeChanges(changes: List<GitManager.GitFileChange>, preview: String): LocalRead {
    val entries = ArrayList<Map<String, Any>>(minOf(changes.size, 400))
    var remainingChars = 65_536
    for (change in changes) {
        if (entries.size == 400 || change.path.length > remainingChars) break
        remainingChars -= change.path.length
        entries.add(mapOf(
            "path" to change.path,
            "changeType" to change.changeType.name,
            "staged" to change.staged,
        ))
    }
    return LocalRead(mapOf(
        "changes" to entries,
        "totalCount" to changes.size,
        "stagedPreview" to preview.take(8000).trimEnd { it.isHighSurrogate() },
    ))
}
