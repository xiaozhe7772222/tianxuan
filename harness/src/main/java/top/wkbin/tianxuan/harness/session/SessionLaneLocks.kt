package top.wkbin.tianxuan.harness.session

import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * One journal lock per session and lane, shared by history, queue and effect writers.
 * Only hold for local journal work, never while invoking providers or tools.
 * Adapted from TianXuan's SessionTreeStore lock and TaiXu v1.18.0's shared lock scope.
 */
internal object SessionLaneLocks {
    private class LaneLock(val mutex: Mutex = Mutex(), var users: Int = 0)
    private val laneLocks = ConcurrentHashMap<Pair<String, String>, LaneLock>()

    suspend fun <T> withRetainedLaneLock(sessionId: String, laneName: String, block: suspend () -> T): T {
        val key = sessionId to laneName
        val holder = laneLocks.compute(key) { _, current ->
            (current ?: LaneLock()).also { it.users++ }
        }!!
        try {
            return holder.mutex.withLock { block() }
        } finally {
            // Count waiters as users. Remove only after the last holder leaves, so a new
            // caller cannot obtain a different mutex while an older waiter is still queued.
            laneLocks.compute(key) { _, current ->
                if (current !== holder) current else holder.takeIf { --it.users > 0 }
            }
        }
    }
}
