package top.wkbin.tianxuan.harness

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ApprovalTimeoutJobsTest {
    @Test(timeout = 5_000)
    fun immediateExpiryCanFinishAfterSuspensionAndCanClaimOnlyOnce() = runBlocking {
        val timers = ApprovalTimeoutJobs()
        val resume = CompletableDeferred<Unit>()
        val finished = CompletableDeferred<Unit>()
        timers.schedule(CoroutineScope(coroutineContext + Dispatchers.Unconfined), "restored") { claim ->
            assertTrue(claim())
            assertFalse(claim())
            resume.await()
            currentCoroutineContext().ensureActive()
            finished.complete(Unit)
        }
        timers.cancel("restored")
        resume.complete(Unit)
        finished.await()
    }

    @Test(timeout = 5_000)
    fun replacingTimerRevokesEarlierClaimWithoutRemovingReplacement() = runBlocking {
        val timers = ApprovalTimeoutJobs()
        val started = CompletableDeferred<Unit>()
        val stale = CompletableDeferred<Boolean>()
        val ready = CompletableDeferred<Unit>()
        val fresh = CompletableDeferred<Boolean>()
        timers.schedule(this, "same") { claim ->
            started.complete(Unit)
            try { awaitCancellation() } finally { stale.complete(claim()) }
        }
        started.await()
        timers.schedule(this, "same") { claim ->
            ready.await()
            fresh.complete(claim())
        }
        assertFalse(stale.await())
        ready.complete(Unit)
        assertTrue(fresh.await())
    }

    @Test(timeout = 5_000)
    fun cancellingOneSessionOrParentDoesNotClaimOrAffectOtherSessions() = runBlocking {
        val timers = ApprovalTimeoutJobs()
        val parent = Job(coroutineContext[Job])
        val scope = CoroutineScope(coroutineContext + parent)
        val cancelled = mutableListOf<String>()
        for (id in listOf("deleted", "other")) {
            timers.schedule(scope, id) { claim ->
                try { awaitCancellation() } finally {
                    if (!claim()) cancelled += id
                    currentCoroutineContext().ensureActive()
                }
            }
        }
        yield()
        timers.cancel("deleted")
        yield()
        assertEquals(listOf("deleted"), cancelled)
        parent.cancelAndJoin()
        assertTrue(parent.isCancelled)
        assertEquals(listOf("deleted", "other"), cancelled)
    }
}
