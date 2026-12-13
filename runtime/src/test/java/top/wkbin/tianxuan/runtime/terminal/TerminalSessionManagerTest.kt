package top.wkbin.tianxuan.runtime.terminal

import com.termux.terminal.TerminalSession
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.core.database.TerminalSessionEntity
import top.wkbin.tianxuan.core.database.TerminalSessionRepository
import top.wkbin.tianxuan.runtime.shell.SessionConfig

class TerminalSessionManagerTest {
    private class Rows : TerminalSessionRepository {
        val data = linkedMapOf<String, TerminalSessionEntity>()
        var afterInsert: suspend () -> Unit = {}
        var beforeList: suspend () -> Unit = {}
        var inserts = 0
        override fun observeAll() = flowOf(data.values.toList())
        override suspend fun listAll(): List<TerminalSessionEntity> {
            beforeList()
            return data.values.toList()
        }
        override suspend fun nextOrder() = (data.values.maxOfOrNull { it.sortOrder } ?: 0) + 1
        override suspend fun upsert(session: TerminalSessionEntity) {
            inserts++
            data[session.id] = session
            afterInsert()
        }
        override suspend fun delete(id: String) { data.remove(id) }
        override suspend fun deleteAll() = data.clear()
        fun remember(id: String, dir: String = "/workspace/app", distro: String = "ubuntu") {
            data[id] = TerminalSessionEntity(id, "saved-$id", dir, 10L, data.size, distro)
        }
    }

    private class Process : TerminalProcess {
        var stops = 0
        var stopFails = false
        var bytes = byteArrayOf()
        override val session: TerminalSession get() = error("Rendering is never needed in manager tests")
        override var isAlive = true
        override suspend fun finish() {
            stops++
            check(!stopFails) { "cannot stop" }
            isAlive = false
        }
        override fun write(data: ByteArray) { bytes += data }
    }

    private var active = "ubuntu"
    private val installed = mutableSetOf("ubuntu", "debian")
    private val paths = mutableMapOf("app" to "/workspace/app", "other" to "/workspace/other")
    private val rows = Rows()
    private val started = mutableListOf<Triple<SessionConfig, String, Process>>()
    private var beforeLaunch: suspend () -> Unit = {}
    private val manager = TerminalSessionManager(
        terminalSessionDao = rows,
        activeDistro = { active },
        installed = { it in installed },
        resolveProject = { paths[it] ?: it.takeIf(paths::containsValue) ?: error("missing project") },
        launch = { config, distro ->
            beforeLaunch()
            val process = Process()
            started += Triple(config, distro, process)
            process
        },
    )

    private suspend fun failure(action: suspend () -> Unit): Throwable =
        runCatching { action() }.exceptionOrNull() ?: throw AssertionError("Expected operation to fail")

    @Test fun opensProjectWithoutImplicitRootAndReusesOnlyMatchingDistroAndDirectory() = runBlocking {
        val first = manager.openOrSwitchToProject("app")
        assertEquals(1, started.size)
        assertEquals("/workspace/app", started.single().first.workingDirectory)
        assertTrue(started.single().first.showBanner)
        assertSame(first, manager.openOrSwitchToProject("/workspace/app", distributionId = " UBUNTU  "))
        val debian = manager.openOrSwitchToProject("app", distributionId = "debian")
        assertNotEquals(first.id, debian.id)
        active = " Debian "
        assertSame(debian, manager.openOrSwitchToProject("app"))
        assertSame(debian, manager.openOrSwitchToProject("app", distributionId = "  "))
        assertNotEquals(debian.id, manager.openOrSwitchToProject("other").id)
        assertEquals(3, rows.data.size)
    }

    @Test fun rejectedProjectNeverActivatesExistingConsoleOrLaunchesFallback() = runBlocking {
        val first = manager.createSession()
        assertEquals("/root", first.workingDirectory)
        val count = started.size
        failure { manager.openOrSwitchToProject("missing") }
        failure { manager.openOrSwitchToProject("app", workingDirectory = "/root") }
        failure { manager.openOrSwitchToProject("app", distributionId = "uninstalled") }
        failure { manager.createSession(workingDirectory = "/workspace/missing") }
        assertEquals(first.id, manager.activeId.value)
        assertEquals(count, started.size)
    }

    @Test fun capturesDistroBeforeSuspendingRestore() = runBlocking {
        rows.beforeList = { active = "debian" }
        val handle = manager.openOrSwitchToProject("app")
        assertEquals("ubuntu", handle.distributionId)
        assertEquals("ubuntu", started.single().second)
        assertEquals("ubuntu", rows.data.values.single().distributionId)
    }

    @Test fun concurrentOpensShareOneNewHandle() = runBlocking {
        beforeLaunch = { yield() }
        val handles = List(25) { async { manager.openOrSwitchToProject("app") } }.awaitAll()
        assertEquals(1, handles.distinct().size)
        assertEquals(1, started.size)
        assertEquals(1, rows.inserts)
    }

    @Test fun restoreKeepsOriginalRowsOrderAndProceedsPastFailures() = runBlocking {
        rows.remember("removed", distro = "removed")
        rows.remember("broken", dir = "/workspace/foo")
        rows.remember("ok", distro = "Debian")
        rows.remember("blank", distro = " ")
        val before = rows.data.toMap()
        val handle = manager.openOrSwitchToProject("app", distributionId = "debian")
        assertEquals("ok", handle.id)
        assertEquals(listOf("removed", "broken", "blank"), manager.restoreFailures.value.map { it.id })
        assertEquals(0, rows.inserts)
        assertEquals(before, rows.data)
        assertEquals(listOf("debian"), started.map { it.second })
    }

    @Test fun retryAndForgetOnlyAffectFailedRecords() = runBlocking {
        rows.remember("missing", dir = "/workspace/future")
        rows.remember("absent", distro = "arch")
        rows.remember("good")
        manager.ensureActive()
        failure { manager.removeFailedRestoration("good") }
        manager.removeFailedRestoration("absent")
        assertEquals(listOf("missing"), manager.restoreFailures.value.map { it.id })
        paths["future"] = "/workspace/future"
        manager.retryFailedRestorations()
        assertTrue(manager.restoreFailures.value.isEmpty())
        assertEquals(setOf("missing", "good"), rows.data.keys)
        assertEquals(setOf("missing", "good"), manager.handles.value.map { it.id }.toSet())
        assertEquals("good", manager.activeId.value)
        assertEquals(2, started.size)
    }

    @Test fun savedRootConsoleDoesNotOverrideAnExplicitProject() = runBlocking {
        rows.remember("root", "/root")
        val handle = manager.openOrSwitchToProject("app")
        assertEquals("/workspace/app", handle.workingDirectory)
        assertEquals(handle.id, manager.activeId.value)
    }

    @Test fun restoredConsoleRespectsCurrentDistro() = runBlocking {
        rows.remember("other", "/root", "debian")
        manager.ensureActive()
        val activeId = manager.activeId.value
        assertNotEquals("other", activeId)
        assertEquals("ubuntu", rows.data.getValue(checkNotNull(activeId)).distributionId)
    }

    @Test fun stalePersistedProjectDoesNotBlockCleanConsoleOrMutateMetadata() = runBlocking {
        rows.remember("missing", "/workspace/gone")
        manager.ensureActive()
        assertEquals("/root", started.single().first.workingDirectory)
        assertEquals("missing", manager.restoreFailures.value.single().id)
        assertTrue("missing" in rows.data)
    }

    @Test fun projectRemovedAfterInitialOpenCannotBeReSelected() = runBlocking {
        val project = manager.openOrSwitchToProject("app")
        val other = manager.openOrSwitchToProject("other")
        paths.remove("app")
        failure { manager.switchTo(project.id) }
        failure { manager.openOrSwitchToProject("app") }
        assertEquals(other.id, manager.activeId.value)
    }

    @Test fun reassignmentDuringRestoreDoesNotSelectThePreviousOccupant() = runBlocking {
        val previous = manager.createSession()
        rows.remember("saved")
        rows.beforeList = {
            paths["replacement"] = "/workspace/app"
            paths["app"] = "/workspace/new"
        }
        failure { manager.openOrSwitchToProject("app") }
        assertEquals(previous.id, manager.activeId.value)
        assertEquals(setOf(previous.id, "saved"), rows.data.keys)
    }

    @Test fun reassignmentDuringPersistRollsBackEvenWhenTheOldPathIsStillRegistered() = runBlocking {
        val previous = manager.createSession()
        rows.afterInsert = {
            paths["replacement"] = "/workspace/app"
            paths["app"] = "/workspace/new"
        }
        failure { manager.openOrSwitchToProject("app") }
        assertEquals(previous.id, manager.activeId.value)
        assertEquals(setOf(previous.id), rows.data.keys)
        assertEquals(previous.id, manager.handles.value.single().id)
        assertEquals(1, started.last().third.stops)
        assertTrue(started.first().third.isAlive)
    }

    @Test fun cancellationOfRegistrationDuringPersistDisposesUnpublishedConsole() = runBlocking {
        rows.afterInsert = { paths.remove("app") }
        failure { manager.openOrSwitchToProject("app") }
        assertTrue(rows.data.isEmpty())
        assertTrue(manager.handles.value.isEmpty())
        assertEquals(1, started.single().third.stops)
    }

    @Test fun removedDistributionDuringLaunchIsNotPublishedOrKept() = runBlocking {
        beforeLaunch = { installed.remove("debian") }
        failure { manager.openOrSwitchToProject("app", distributionId = "debian") }
        assertTrue(rows.data.isEmpty())
        assertTrue(manager.handles.value.isEmpty())
        assertEquals(1, started.single().third.stops)
    }

    @Test fun returningToRemovedProjectOrSelectingExitedSessionIsNotASuccessfulSwitch() = runBlocking {
        val project = manager.openOrSwitchToProject("app")
        paths.remove("app")
        failure { manager.ensureActive() }
        started.single().third.isAlive = false
        failure { manager.switchTo(project.id) }
        assertEquals(1, started.size)
    }

    @Test fun cancelledRestoreCanResumeWithoutDuplicatingAlreadyPublishedRows() = runBlocking {
        rows.remember("one")
        rows.remember("two", "/workspace/other")
        beforeLaunch = { if (started.size == 1) throw CancellationException("cancelled") }
        assertTrue(failure { manager.ensureActive() } is CancellationException)
        assertTrue(manager.restoreFailures.value.isEmpty())
        beforeLaunch = {}
        manager.ensureActive()
        assertEquals(listOf("one", "two"), manager.handles.value.map { it.id })
        assertEquals(2, started.size)
        assertEquals(0, rows.inserts)
    }

    @Test fun cancelledInsertRollsBackAndDisposesBeforeAnyHandleIsPublished() = runBlocking {
        val entering = CompletableDeferred<Unit>()
        val stalled = CompletableDeferred<Unit>()
        rows.afterInsert = { entering.complete(Unit); stalled.await() }
        val job = launch { manager.openOrSwitchToProject("app") }
        entering.await()
        job.cancelAndJoin()
        assertTrue(rows.data.isEmpty())
        assertTrue(manager.handles.value.isEmpty())
        assertNull(manager.activeId.value)
        assertEquals(1, started.single().third.stops)
    }

    @Test fun databaseFailureRollsBackAndKeepsPreviousSelection() = runBlocking {
        val existing = manager.createSession()
        rows.afterInsert = { error("simulated database failure") }
        assertEquals("simulated database failure", failure { manager.openOrSwitchToProject("app") }.message)
        assertEquals(existing.id, manager.activeId.value)
        assertEquals(setOf(existing.id), rows.data.keys)
        assertEquals(1, started.last().third.stops)
        assertTrue(started.first().third.isAlive)
    }

    @Test fun closedProjectIsRestartedInItsOriginalDistroNotRoot() = runBlocking {
        val project = manager.openOrSwitchToProject("app", distributionId = "debian")
        manager.closeSession(project.id)
        val replacement = manager.handles.value.single()
        assertNotEquals(project.id, replacement.id)
        assertEquals("debian", replacement.distributionId)
        assertEquals("/workspace/app", replacement.workingDirectory)
        assertEquals(1, started.first().third.stops)
        assertFalse(project.id in rows.data)
    }

    @Test fun resetOfMissingProjectFailsClosed() = runBlocking {
        val project = manager.openOrSwitchToProject("app")
        paths.clear()
        failure { manager.closeSession(project.id) }
        assertEquals(1, started.size)
        assertTrue(manager.handles.value.isEmpty())
        assertNull(manager.activeId.value)
    }

    @Test fun terminalInputNeverReachesDeadOrClosedProcess() = runBlocking {
        val first = manager.openOrSwitchToProject("app")
        manager.paste(first.id, "abc")
        val process = started.single().third
        process.isAlive = false
        manager.interrupt(first.id)
        val second = manager.openOrSwitchToProject("app")
        assertTrue(first !== second)
        assertEquals("abc", process.bytes.decodeToString())
        manager.closeAllSessions()
        manager.paste(second.id, "after-close")
        assertTrue(started.last().third.bytes.isEmpty())
    }

    @Test fun failedCleanupRetainsOnlyUnconfirmedProcessForRetry() = runBlocking {
        val one = manager.openOrSwitchToProject("app")
        manager.openOrSwitchToProject("other")
        started.first().third.stopFails = true
        failure { manager.closeAllSessions() }
        assertEquals(listOf(one.id), manager.handles.value.map { it.id })
        assertEquals(setOf(one.id), rows.data.keys)
        started.first().third.stopFails = false
        manager.closeAllSessions()
        assertTrue(rows.data.isEmpty())
        assertTrue(manager.handles.value.isEmpty())
        assertNull(manager.activeId.value)
    }

    @Test fun closeAllWaitsForInFlightCreationAndDoesNotLeakSessions() = runBlocking {
        val blocked = CompletableDeferred<Unit>()
        val resume = CompletableDeferred<Unit>()
        rows.afterInsert = { blocked.complete(Unit); resume.await() }
        val create = async { manager.openOrSwitchToProject("app") }
        blocked.await()
        val close = async { manager.closeAllSessions() }
        yield()
        resume.complete(Unit)
        create.await()
        close.await()
        assertEquals(1, started.single().third.stops)
        assertTrue(manager.handles.value.isEmpty())
        assertTrue(rows.data.isEmpty())
    }
}
