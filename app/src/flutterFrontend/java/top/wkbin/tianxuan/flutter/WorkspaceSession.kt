package top.wkbin.tianxuan.flutter

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import top.wkbin.tianxuan.runtime.WorkspaceProject
import top.wkbin.tianxuan.runtime.WorkspaceTextDocument

/** One engine, one listener, one project cursor shared by all panes. */
internal class WorkspaceSession(private val access: WorkspaceAccess) {
    val id = workspaceToken()
    private val gate = Mutex()
    private var revision = 0L
    private var projects = emptyMap<String, ProjectBinding>()
    private var selectedId: String? = null
    private var stack = emptyList<BoundNode>()
    private var entries = emptyMap<String, BoundNode>()
    private var pageIndex = 0
    private var hasNext = false
    private var opened: Opened? = null
    private data class Opened(val id: String, val name: String, val version: WorkspaceTextDocument)

    /** Recollecting Room after a pause validates the previous selection before publishing it. */
    suspend fun observe(send: (WorkspaceFrame) -> Unit) {
        try {
            access.registeredProjects().collect { rows ->
                gate.withLock {
                    val issue = reconcile(rows)
                    currentCoroutineContext().ensureActive()
                    send(snapshot(issue))
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            gate.withLock {
                reset()
                projects = emptyMap()
                send(snapshot(WorkspaceIssue.UNAVAILABLE))
            }
        }
    }

    private suspend fun reconcile(rows: List<ProjectBinding>): WorkspaceIssue? {
        val previous = projects.entries.associateBy { it.value.entity.name }
        val next = rows.associateBy { binding ->
            previous[binding.entity.name]?.takeIf { binding.matches(it.value) }?.key ?: workspaceToken()
        }
        val selected = selectedId
        val valid = selected == null || next[selected]?.let { access.authorize(it) } != null
        currentCoroutineContext().ensureActive()
        projects = next
        if (!valid) {
            reset()
            return WorkspaceIssue.CHANGED
        }
        return null
    }

    suspend fun authorize(projectId: String): WorkspaceProject? = gate.withLock {
        if (selectedId != projectId) return@withLock null
        val binding = projects[projectId] ?: return@withLock null
        access.authorize(binding)
    }

    suspend fun handle(request: WorkspaceRequest): WorkspaceFrame = gate.withLock {
        if (request.session != id) reject(WorkspaceIssue.STALE)
        if (request.revision != revision) return@withLock snapshot(WorkspaceIssue.STALE)
        val issue = try {
            perform(request.action)
            null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (e: WorkspaceRejected) {
            if (e.issue == WorkspaceIssue.CHANGED || e.issue == WorkspaceIssue.ACCESS) reset()
            e.issue
        } catch (_: Exception) {
            WorkspaceIssue.UNAVAILABLE
        }
        currentCoroutineContext().ensureActive()
        snapshot(issue)
    }

    private suspend fun perform(action: WorkspaceAction) {
        if (action is WorkspaceAction.Select) {
            if (selectedId != null) reject(WorkspaceIssue.STALE)
            val target = projects[action.projectId] ?: reject(WorkspaceIssue.STALE)
            val page = access.page(target, null, 0)
            selectedId = action.projectId
            show(emptyList(), page)
            return
        }
        if (action == WorkspaceAction.Refresh && selectedId == null) {
            reconcile(access.reload())?.let(::reject)
            return
        }
        val binding = projects[selectedId] ?: reject(WorkspaceIssue.STALE)
        val document = opened
        if (action is WorkspaceAction.Save) {
            if (document == null || document.id != action.previewId) reject(WorkspaceIssue.STALE)
            val next = access.save(binding, document.version, action.text)
            opened = Opened(workspaceToken(), document.name, next)
            return
        }
        if (action == WorkspaceAction.Back && document == null && stack.isEmpty()) {
            reset()
            return
        }
        if (document != null && action != WorkspaceAction.Back) reject(WorkspaceIssue.STALE)
        if (action is WorkspaceAction.Open) {
            val node = entries[action.entryId] ?: reject(WorkspaceIssue.STALE)
            if (node.item.isDirectory) {
                show(stack + node, access.page(binding, node, 0))
            } else {
                val version = access.open(binding, node)
                opened = Opened(workspaceToken(), node.item.name, version)
            }
            return
        }
        val nextPath = if (action == WorkspaceAction.Back && document == null) stack.dropLast(1) else stack
        val nextIndex = when (action) {
            WorkspaceAction.Next -> if (hasNext) pageIndex + 1 else reject(WorkspaceIssue.STALE)
            WorkspaceAction.Previous -> if (pageIndex > 0) pageIndex - 1 else reject(WorkspaceIssue.STALE)
            WorkspaceAction.Back -> if (document != null) pageIndex else 0
            WorkspaceAction.Refresh -> pageIndex
            else -> reject(WorkspaceIssue.STALE)
        }
        try {
            show(nextPath, access.page(binding, nextPath.lastOrNull(), nextIndex))
        } catch (e: WorkspaceRejected) {
            // A deleted parent must never trap the user inside a dead editor.
            if (action == WorkspaceAction.Back) reset()
            throw e
        }
    }

    private fun show(folders: List<BoundNode>, page: BoundPage) {
        opened = null
        stack = folders
        pageIndex = page.index
        hasNext = page.hasNext
        entries = page.entries.associateBy { workspaceToken() }
    }

    private fun reset() {
        // Retire this project's handle even if the same project is picked again (A → B → A).
        val retiring = selectedId
        if (retiring != null) projects = projects.entries.associate {
            (if (it.key == retiring) workspaceToken() else it.key) to it.value
        }
        selectedId = null
        show(emptyList(), BoundPage(0, emptyList(), false))
    }

    private fun snapshot(issue: WorkspaceIssue? = null) = WorkspaceFrame(
        session = id,
        revision = ++revision,
        projects = projects.map { (token, binding) ->
            ProjectRow(token, binding.project.name, binding.project.projectType.name, binding.shared)
        },
        selectedId = selectedId,
        folders = stack.map { it.item.name },
        entries = if (opened != null) emptyList() else entries.map { (token, node) ->
            EntryRow(token, node.item.name, node.item.isDirectory, node.item.sizeBytes)
        },
        page = pageIndex,
        hasNext = hasNext && opened == null,
        preview = opened?.let { PreviewRow(it.id, it.name, it.version.text) },
        issue = issue,
    )
}
