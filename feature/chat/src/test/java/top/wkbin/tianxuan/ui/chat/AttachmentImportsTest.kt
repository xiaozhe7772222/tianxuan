package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.After
import org.junit.Assert.*
import org.junit.Test
import top.wkbin.tianxuan.core.common.files.PayloadTooLargeException

class AttachmentImportsTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val ids = MutableStateFlow("s")
    private val released = mutableListOf<String>()
    private val notices = mutableListOf<ImportSummary>()
    private val drafts = SessionComposerDrafts<String>(ids, scope, DraftSnapshot(), {}, released::add, {})
    private val calls = mutableListOf<Pair<String, Long>>()
    private val gate = CompletableDeferred<Unit>()
    private val mb = 1024L * 1024
    private var ownerExists: (String) -> Boolean = { true }
    private val actions = AttachmentImports<String, String>(
        scope, drafts,
        ownerExists = { ownerExists(it) },
        size = { when (it) {
            "big" -> ImportSize(50 * mb)
            "heavy" -> ImportSize(40 * mb)
            "inflated" -> ImportSize(3, 25 * mb.toInt())
            "lie" -> ImportSize(51 * mb)
            else -> ImportSize(5)
        } },
        copy = { item, _, limit, _ ->
            calls += item to limit
            when (item) {
                "hold" -> gate.await()
                "failure" -> error("bad provider")
                "rejected" -> throw PayloadTooLargeException(limit, limit + 1)
            }
            item
        },
        release = released::add,
        notify = notices::add,
        io = Dispatchers.Unconfined,
    )

    @After fun close() { scope.cancel() }

    @Test fun delayedCopyAndSecondPickerHaveIndependentOwners() {
        actions.picked(listOf("hold"), true, "s")
        ids.value = "b"
        assertFalse(drafts.current().processing)
        actions.picked(listOf("second"), true, "b")
        assertTrue(drafts.current().processing)
        gate.complete(Unit)
        assertEquals(listOf("second"), drafts.current().content.attachments)
        ids.value = "s"
        assertEquals(listOf("hold"), drafts.current().content.attachments)
        assertFalse(drafts.current().processing)
    }

    @Test fun attachCountAppliesAcrossSuccessivePicks() {
        actions.picked(List(8) { "file$it" }, false, "s")
        actions.picked(listOf("last", "skip1", "skip2"), false, "s")
        assertEquals(9, calls.size)
        assertEquals("last", drafts.current().content.attachments.last())
        assertEquals(listOf(ImportSummary(0, 2)), notices)
    }

    @Test fun cancellationCleansStagedItemsAndReleasesBusyState() {
        actions.picked(listOf("a", "hold"), true, "s")
        actions.picked(listOf("queued"), true, "s")
        scope.cancel()
        assertFalse(drafts.current().processing)
        assertEquals(listOf("a"), released)
        assertTrue(drafts.current().content.attachments.isEmpty())
        assertTrue(notices.isEmpty())
    }

    @Test fun deletionDuringImportDiscardsLateCopyAndSkipsQueuedWork() {
        actions.picked(listOf("hold"), false, "s")
        actions.picked(listOf("never"), false, "s")
        drafts.discard("s")
        ids.value = "other"
        gate.complete(Unit)
        assertEquals(listOf("hold"), released)
        assertEquals(1, calls.size)
        assertFalse(drafts.current().processing)
        assertTrue(drafts.current().content.attachments.isEmpty())
    }

    @Test fun memoryAndDiskBudgetsApplyToActualBytes() {
        actions.picked(listOf("inflated", "lie", "ok", "failure", "rejected"), true, "s")
        assertEquals(listOf("ok"), drafts.current().content.attachments)
        assertEquals(listOf("inflated", "lie"), released)
        assertEquals(listOf(ImportSummary(1, 3)), notices)
        assertFalse(drafts.current().processing)
    }

    @Test fun aggregateBudgetIsSharedByDraftsAndPassedToInputStream() {
        actions.picked(List(5) { "big" } + "heavy", false, "s")
        ids.value = "b"
        actions.picked(listOf("legal"), false, "b")
        assertEquals(10 * mb, calls.last().second)
        drafts.discard("s")
        actions.picked(listOf("more"), false, "b")
        assertEquals(50 * mb, calls.last().second)
    }

    @Test fun restoredPickerCannotStageIntoAnAlreadyDeletedSession() {
        ownerExists = { it == "s" }
        actions.picked(listOf("stale"), true, "removed-before-process-start")
        assertTrue(calls.isEmpty())
        assertTrue(drafts.allPendingFiles().isEmpty())
        assertTrue(notices.isEmpty())
    }

    @Test fun externalDeletionBeforeCopyReturnsReleasesTheFile() {
        actions.picked(listOf("hold"), true, "s")
        ownerExists = { false }
        gate.complete(Unit)
        assertEquals(listOf("hold"), released)
        assertTrue(drafts.allPendingFiles().isEmpty())
        assertFalse(drafts.current().processing)
    }

    @Test fun transientOwnerReadFailureDoesNotLeaveComposerPending() {
        drafts.input("survive")
        ownerExists = { error("temporarily unavailable") }
        actions.picked(listOf("blocked"), false, "s")
        assertTrue(calls.isEmpty())
        assertTrue(drafts.current().canSend)
        assertEquals(listOf(ImportSummary(1, 0)), notices)
        ownerExists = { true }
        actions.picked(listOf("retry"), false, "s")
        assertEquals(listOf("retry"), drafts.current().content.attachments)
    }

    @Test fun emptyAndDeletedOwnersCannotConsumeResources() {
        actions.picked(listOf("wrong"), true, "")
        drafts.discard("s")
        actions.picked(listOf("late"), false, "s")
        assertTrue(calls.isEmpty())
    }
}
