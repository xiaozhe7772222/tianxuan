package top.wkbin.tianxuan.harness.projection

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import top.wkbin.tianxuan.core.database.HarnessSessionRepository
import top.wkbin.tianxuan.harness.session.SessionTreeStore

/**
 * Read-only entry used by HarnessLoop after the completed operation has settled.
 * Neither a missing session nor a failed read proves that the branch is empty.
 */
internal suspend fun SessionProjectionRegistry.refreshCompletedSession(
    sessId: String,
    sessionDao: HarnessSessionRepository,
    messageStore: SessionTreeStore,
) {
    val header = sessionDao.findById(sessId) ?: return
    check(header.id == sessId) { "Mismatched projection header" }
    val window = messageStore.projectionWindow(sessId) ?: return
    currentCoroutineContext().ensureActive()
    replaceSnapshot(
        ProjectionSessionMeta(
            id = header.id,
            createdAt = header.createdAt,
            cwd = header.workspace,
            parentSessionId = header.parentSessionId,
            isSeeded = header.isSeeded,
            origin = header.origin,
            delegationDepth = header.delegationDepth,
        ),
        window,
    )
}
