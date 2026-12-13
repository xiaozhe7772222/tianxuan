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
import top.wkbin.tianxuan.harness.PendingMessage
import top.wkbin.tianxuan.harness.QueuedPrompt
import top.wkbin.tianxuan.harness.queue.PromptQueue

class QueuedPromptActionsTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val session = MutableStateFlow("a")
    private val busy = MutableStateFlow(false)
    private val original = QueuedPrompt("row", PromptQueue.NEXT_RUN, PendingMessage("queued"))
    private val rows = MutableStateFlow(listOf(original))
    private val drafts = SessionComposerDrafts<String>(session, scope, DraftSnapshot(), {}, {}, {})
    private val calls = mutableListOf<String>()
    private val notices = mutableListOf<QueueNotice>()
    private var take: suspend () -> QueuedPrompt? = { original }
    private var convert: suspend () -> Boolean = { true }
    private val actions = QueuedPromptActions(
        scope, session, busy, rows, drafts,
        take = { id, owner -> calls += "take:$owner:$id"; take() },
        convert = { id, owner -> calls += "convert:$owner:$id"; convert() },
        notice = notices::add,
    )

    @After fun close() = scope.cancel()

    @Test fun staleSessionOrRowNeverMutatesEvenWhenProjectionLags() {
        session.value = "b"
        drafts.input("untouched")
        for (action in QueueAction.entries) actions.dispatch(action, "a", "row")
        assertEquals("untouched", drafts.current().content.text)
        session.value = "a"
        busy.value = true
        for (action in QueueAction.entries) actions.dispatch(action, "a", "row")
        busy.value = false
        rows.value = listOf(original.copy(id = "new"))
        for (action in QueueAction.entries) actions.dispatch(action, "a", "row")
        assertTrue(calls.isEmpty())
        assertTrue(notices.isEmpty())
        assertEquals("", drafts.current().content.text)
    }

    @Test fun consumedRowCannotOverwriteTextOrTriggerSecondSteer() {
        take = { null }
        convert = { false }
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        actions.dispatch(QueueAction.STEER, "a", original.id)
        assertEquals(listOf("take:a:row", "convert:a:row"), calls)
        assertEquals(listOf(QueueNotice.CHANGED, QueueNotice.CHANGED), notices)
        assertEquals("", drafts.current().content.text)
    }

    @Test fun doubleTapAndSwitchWhileTakingUseExactRowAndKeepBothDrafts() {
        val gate = CompletableDeferred<QueuedPrompt>()
        take = { gate.await() }
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        actions.dispatch(QueueAction.STEER, "a", original.id)
        actions.dispatch(QueueAction.REMOVE, "a", original.id)
        drafts.input("typed while editing")
        session.value = "b"
        drafts.input("keep me")
        gate.complete(original.copy(message = PendingMessage("actual row")))
        assertEquals(listOf("take:a:row"), calls)
        assertEquals("keep me", drafts.current().content.text)
        session.value = "a"
        assertEquals("typed while editing\n\nactual row", drafts.current().content.text)
    }

    @Test fun editingNeverDropsImagesOrReplacesAnotherDraft() {
        rows.value = listOf(original.copy(message = PendingMessage("with image", listOf("data:image"))))
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        rows.value = listOf(original)
        drafts.input("draft")
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        assertEquals("draft", drafts.current().content.text)
        drafts.input("")
        val lease = drafts.beginImport("a")!!
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        drafts.finish(lease, listOf("attachment"))
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        assertEquals(listOf(QueueNotice.EDIT_MEDIA) + List(3) { QueueNotice.EDIT_DRAFT }, notices)
        assertTrue(calls.isEmpty())
    }

    @Test fun alreadySteeringIsNotMovedAgainAndRemovalDoesNotEdit() {
        rows.value = listOf(original.copy(queue = PromptQueue.STEER))
        actions.dispatch(QueueAction.STEER, "a", original.id)
        actions.dispatch(QueueAction.REMOVE, "a", original.id)
        assertEquals(listOf("take:a:row"), calls)
        assertEquals("", drafts.current().content.text)
        assertTrue(notices.isEmpty())
    }

    @Test fun failuresAndCancellationReleaseTheInFlightGuard() {
        take = { error("interrupted database write") }
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        take = { throw kotlinx.coroutines.CancellationException() }
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        take = { original }
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        assertEquals(listOf(QueueNotice.FAILURE), notices)
        assertEquals("queued", drafts.current().content.text)
    }

    @Test fun lifecycleCancellationWhileEditingDoesNotReanimateDiscardedDrafts() {
        val gate = CompletableDeferred<QueuedPrompt>()
        take = { gate.await() }
        actions.dispatch(QueueAction.EDIT, "a", original.id)
        scope.cancel()
        gate.complete(original)
        assertTrue(notices.isEmpty())
        assertEquals("", drafts.current().content.text)
    }
}
