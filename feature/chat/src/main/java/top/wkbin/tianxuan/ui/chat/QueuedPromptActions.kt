// SPDX-License-Identifier: GPL-3.0
// TianXuan, 2026-12-13. Actions are keyed to the rendered row, never to its list position.
package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import top.wkbin.tianxuan.harness.QueuedPrompt
import top.wkbin.tianxuan.harness.queue.PromptQueue

internal enum class QueueAction { EDIT, REMOVE, STEER }
internal enum class QueueNotice { CHANGED, EDIT_MEDIA, EDIT_DRAFT, FAILURE }

/** Main dispatcher only. The harness compares and removes/moves the ID in one operation. */
internal class QueuedPromptActions<A>(
    private val scope: CoroutineScope,
    private val session: StateFlow<String>,
    private val initializing: StateFlow<Boolean>,
    private val prompts: StateFlow<List<QueuedPrompt>>,
    private val drafts: SessionComposerDrafts<A>,
    private val take: suspend (promptId: String, targetSessionId: String) -> QueuedPrompt?,
    private val convert: suspend (promptId: String, targetSessionId: String) -> Boolean,
    private val notice: (QueueNotice) -> Unit,
) {
    private val inFlight = mutableSetOf<Pair<String, String>>()

    fun dispatch(action: QueueAction, owner: String, id: String) {
        if (owner.isBlank() || id.isBlank()) return
        scope.launch {
            if (owner != session.value || initializing.value) return@launch
            val row = prompts.value.singleOrNull { it.id == id } ?: return@launch
            val key = owner to id
            if (!inFlight.add(key)) return@launch
            try {
                when (action) {
                    QueueAction.STEER -> if (row.queue == PromptQueue.NEXT_RUN && !convert(id, owner)) {
                        report(owner, QueueNotice.CHANGED)
                    }
                    QueueAction.REMOVE -> if (take(id, owner) == null) report(owner, QueueNotice.CHANGED)
                    QueueAction.EDIT -> edit(owner, row)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                report(owner, QueueNotice.FAILURE)
            } finally {
                inFlight.remove(key)
            }
        }
    }

    private suspend fun edit(owner: String, row: QueuedPrompt) {
        // The queue only retains encoded image payloads, not a disposable draft file.
        // Never silently strip an image or overwrite an existing draft to enter edit mode.
        if (row.message.imageUrls.isNotEmpty()) return report(owner, QueueNotice.EDIT_MEDIA)
        val draft = drafts.current()
        if (draft.owner != owner || draft.processing || draft.content.text.isNotEmpty() ||
            draft.content.attachments.isNotEmpty()
        ) return report(owner, QueueNotice.EDIT_DRAFT)
        val taken = take(row.id, owner)
        if (taken == null || taken.id != row.id) return report(owner, QueueNotice.CHANGED)
        // A suspend point may separate the click and the durable dequeue. Never write
        // to the newly visible tab or destroy text typed while the database responded.
        drafts.restoreQueuedText(owner, taken.message.text)
    }

    private fun report(owner: String, value: QueueNotice) {
        if (session.value == owner && !initializing.value) notice(value)
    }
}
