package top.wkbin.tianxuan.ui.workspace

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.core.common.result.AppError
import top.wkbin.tianxuan.core.common.result.AppResult
import top.wkbin.tianxuan.runtime.WorkspaceTextDocument
import top.wkbin.tianxuan.core.common.result.ErrorCode

/** Exercise the same asynchronous request owner as WorkspaceViewModel, not a fake UI policy. */
class WorkspaceFileRequestsTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val errors = mutableListOf<String?>()
    private val writes = mutableListOf<Triple<String, String, String>>()
    private val failure = AppResult.Failure(AppError(ErrorCode.IO, "failed"))
    private var saved = 0
    private var exit = 0
    private var finish = CompletableDeferred<AppResult<Unit>>()
    private var read: suspend (String) -> AppResult<String> = { AppResult.Success("initial") }
    private var list: suspend (String) -> AppResult<List<String>> = { AppResult.Success(listOf(it)) }
    private var access: suspend (String) -> Boolean = { false }
    private val bases = mutableListOf<String>()
    private inner class Snapshot(val project: String, val path: String, override val text: String) : WorkspaceTextDocument {
        override suspend fun save(content: String): AppResult<WorkspaceTextDocument> {
            bases.add(text)
            writes.add(Triple(project, path, content))
            return finish.await().map { Snapshot(project, path, content) }
        }
    }
    private val files = WorkspaceFileRequests(
        scope, { access(it) }, { _, path -> list(path) },
        { project, path -> read(path).map { Snapshot(project, path, it) } },
        { _, message -> errors.add(message) }, { saved++ },
    )

    @After fun tearDown() = scope.cancel()

    @Test fun newerEditsRemainDirtyAndSaveExitWaitsForCurrentSnapshot() {
        files.open("project", "file")
        files.change("one")
        files.save(null) { exit++ }
        files.change("two")
        files.save("ignored duplicate") { exit++ }
        assertEquals(listOf(Triple("project", "file", "one")), writes)
        finish.complete(AppResult.Success(Unit))
        assertTrue(files.dirty.value)
        assertFalse(files.saving.value)
        assertEquals("two", files.content.value)
        assertEquals(0, exit)
        assertEquals(0, saved)
        files.save(null) { exit++ }
        assertEquals("two", writes.last().third)
        assertEquals(listOf("initial", "one"), bases)
        assertFalse(files.dirty.value)
        assertEquals(1, saved)
        assertEquals(1, exit)
    }

    @Test fun failedSaveAndExitPreservesDraftAndUsesOriginalVersionForRetry() {
        files.open("project", "notes")
        files.save("my draft") { exit++ }
        finish.complete(failure)
        files.open("project", "notes")
        assertTrue(files.dirty.value)
        assertEquals("my draft", files.content.value)
        assertEquals(0, exit)
        assertEquals(0, saved)
        finish = CompletableDeferred(AppResult.Success(Unit))
        files.save(null) { exit++ }
        assertEquals(listOf("initial", "initial"), bases)
        assertEquals(1, exit)
    }

    @Test fun emptiedDraftSurvivesFailureAndRemountInsteadOfRestoringOldText() {
        files.open("a", "notes.txt")
        files.change("")
        files.save(null, null)
        finish.complete(failure)
        assertEquals("", writes.single().third)
        assertEquals(listOf("failed"), errors)
        assertTrue(files.dirty.value)
        assertFalse(files.saving.value)
        files.open("a", "notes.txt")
        assertEquals("", files.content.value)
        assertTrue(files.dirty.value)
        files.reset()
        assertEquals("initial", files.content.value)
        assertFalse(files.dirty.value)
    }

    @Test fun lateSaveDoesNotCloseOrReplaceAnotherDocument() {
        files.open("a", "item.txt")
        files.save("old") { exit++ }
        files.close()
        files.open("b", "item.txt")
        files.change("new draft")
        finish.complete(AppResult.Success(Unit))
        assertEquals(0, exit)
        assertTrue(files.dirty.value)
        files.save(null, null)
        assertEquals(Triple("b", "item.txt", "new draft"), writes.last())
    }

    @Test fun samePathReopenedAfterCloseReadsOnlyAfterExistingWriteFinishes() {
        var reads = 0
        read = { AppResult.Success("read ${++reads}") }
        files.open("a", "a")
        files.save("new") { exit++ }
        files.close()
        files.open("a", "a")
        assertTrue(files.loading.value)
        assertEquals(1, reads)
        finish.complete(AppResult.Success(Unit))
        assertEquals(0, exit)
        assertFalse(files.loading.value)
        assertEquals("read 2", files.content.value)
    }

    @Test fun failedAndSupersededReadsNeverProvideAnEditablePreviousTarget() {
        val old = CompletableDeferred<AppResult<String>>()
        read = { if (it == "first") old.await() else failure }
        files.open("a", "first")
        files.open("a", "last")
        old.complete(AppResult.Success("do not reinsert"))
        files.save("blocked", null)
        assertEquals("", files.content.value)
        assertFalse(files.loading.value)
        assertTrue(writes.isEmpty())
        files.close()
        assertNull(files.openedPath.value)
    }

    @Test fun staleDirectoryResultAndErrorNeverOverwriteNewerListingEvenOnSamePath() {
        val slow = CompletableDeferred<AppResult<List<String>>>()
        val stale = CompletableDeferred<AppResult<List<String>>>()
        list = { slow.await() }
        files.refresh("p", "a")
        list = { stale.await() }
        files.refresh("p", "b")
        list = { AppResult.Success(listOf("current")) }
        files.refresh("p", "a")
        stale.complete(failure)
        slow.complete(AppResult.Success(listOf("obsolete")))
        assertEquals(listOf("current"), files.items.value)
        assertTrue(errors.isEmpty())
        list = { failure }
        files.refresh("q", "failed")
        assertTrue(files.items.value.isEmpty())
        assertEquals(listOf("failed"), errors)
        assertFalse(files.loading.value)
    }

    @Test fun stalePermissionQueryCannotSetBannerOrStopCurrentLoading() {
        val oldAccess = CompletableDeferred<Boolean>()
        val newList = CompletableDeferred<AppResult<List<String>>>()
        access = { it == "old" && oldAccess.await() }
        list = { newList.await() }
        files.refresh("old", "")
        files.refresh("new", "")
        oldAccess.complete(true)
        assertFalse(files.limited.value)
        assertTrue(files.loading.value)
        newList.complete(AppResult.Success(listOf("new")))
        assertFalse(files.loading.value)
        assertEquals(listOf("new"), files.items.value)
    }
}
