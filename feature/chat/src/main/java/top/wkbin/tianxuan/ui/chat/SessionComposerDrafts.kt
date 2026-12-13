// SPDX-License-Identifier: GPL-3.0
// TianXuan adaptation, 2026-12-13. Design reference: TaiXu v1.18.0 (50bccfee),
// SessionComposerDrafts.kt and ComposerAttachmentActions.kt. One atomic UI projection.
package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

internal data class DraftSnapshot(
    val selected: String = "",
    val texts: Map<String, String> = emptyMap(),
)

internal data class DraftContent<A>(
    val text: String = "",
    val attachments: List<A> = emptyList(),
    val pins: Set<String> = emptySet(),
)

internal data class ComposerState<A>(
    val owner: String,
    val content: DraftContent<A> = DraftContent(),
    val processing: Boolean = false,
) {
    val canSend: Boolean get() = owner.isNotBlank() && !processing &&
        (content.text.isNotBlank() || content.attachments.isNotEmpty())
}

/**
 * All events on the ViewModel's main dispatcher. A picker and its asynchronous copy
 * carry the owner from before the picker opened, not the session visible on return.
 * No file URI, bitmap or image payload is ever put into Android's saved state.
 */
internal class SessionComposerDrafts<A>(
    private val sessions: StateFlow<String>,
    scope: CoroutineScope,
    restored: DraftSnapshot,
    private val persist: (DraftSnapshot) -> Unit,
    private val release: (A) -> Unit,
    private val onLimited: () -> Unit,
) {
    class Import internal constructor(internal val owner: String) {
        internal var done = false
    }

    private val byId = linkedMapOf<String, DraftContent<A>>().apply {
        restored.texts.forEach { (id, text) -> put(id, DraftContent(text)) }
    }
    private val deleted = mutableSetOf<String>()
    private val pending = mutableSetOf<Import>()
    private var startupOwner: String? = null
    private var limited = false
    private var active = sessions.value.ifBlank { restored.selected }
    private val mutable = MutableStateFlow(ComposerState<A>(active))
    val state = mutable.asStateFlow()

    init {
        select(active)
        scope.launch {
            sessions.collect { if (it.isNotBlank() && it != active && it !in deleted) select(it) }
        }
    }

    private fun select(id: String) {
        // The sole legacy draft had no ID. Adopt it once, never on later switches.
        if (startupOwner == null && id.isNotBlank()) {
            startupOwner = id
            val unassigned = byId.remove("")
            if (unassigned != null) {
                val existing = content(id)
                byId[id] = existing.copy(
                    text = listOf(existing.text, unassigned.text).filter(String::isNotEmpty).joinToString("\n\n"),
                    pins = existing.pins + unassigned.pins,
                )
            }
        }
        active = id
        byId.remove(id)?.let { byId[id] = it }
        publish()
    }

    fun current(): ComposerState<A> {
        val id = sessions.value
        if (id.isNotBlank() && id != active && id !in deleted) select(id)
        return state.value
    }

    private fun content(id: String) = byId[id] ?: DraftContent<A>()

    private fun change(owner: String, apply: (DraftContent<A>) -> DraftContent<A>) {
        val id = owner.ifBlank { startupOwner.orEmpty() }
        if (id in deleted) return
        val next = apply(content(id))
        byId.remove(id)
        if (next != DraftContent<A>()) byId[id] = next
        publish()
    }

    fun input(text: String, owner: String = current().owner) = change(owner) { it.copy(text = text) }

    fun appendStarter(owner: String, text: String) {
        if (owner.isBlank() || text.isBlank() || owner != sessions.value || owner != current().owner) return
        appendText(owner, text)
    }

    fun restoreQueuedText(owner: String, text: String) = appendText(owner, text)

    private fun appendText(owner: String, text: String) = change(owner) {
        it.copy(text = if (it.text.isEmpty()) text else it.text + "\n\n" + text)
    }

    fun updatePins(owner: String, transform: (Set<String>) -> Set<String>) =
        change(owner) { it.copy(pins = transform(it.pins)) }

    fun beginImport(owner: String): Import? {
        if (owner.isBlank() || owner in deleted) return null
        return Import(owner).also { pending += it; publish(save = false) }
    }

    /** Called sequentially before each batch; budgets count already staged files, too. */
    fun pendingFiles(lease: Import): List<A>? =
        if (lease in pending) content(lease.owner).attachments else null

    fun allPendingFiles(): List<A> = byId.values.flatMap { it.attachments }

    fun finish(lease: Import, files: List<A>): Boolean {
        if (lease.done) return false
        lease.done = true
        if (!pending.remove(lease)) {
            files.forEach(release)
            return false
        }
        change(lease.owner) { it.copy(attachments = it.attachments + files) }
        return true
    }

    fun remove(owner: String, file: A) {
        val items = content(owner).attachments
        if (file !in items) return
        change(owner) { it.copy(attachments = items - file) }
        release(file)
    }

    /** Only transfer the files to a message when the matching composer is ready. */
    fun takeForSend(owner: String, publish: (List<A>) -> List<A>? = { it }): DraftContent<A>? {
        val current = current()
        if (owner != sessions.value || owner != current.owner || !current.canSend) return null
        val published = publish(current.content.attachments) ?: return null
        change(owner) { it.copy(text = "", attachments = emptyList()) }
        return current.content.copy(attachments = published)
    }

    fun discard(owner: String) {
        if (owner.isBlank() || !deleted.add(owner)) return
        pending.removeAll { it.owner == owner }
        val old = byId.remove(owner)
        if (owner == active) active = ""
        current()
        publish()
        old?.attachments?.forEach(release)
    }

    fun close() {
        pending.clear()
        val files = allPendingFiles()
        byId.clear()
        files.forEach(release)
    }

    private fun publish(save: Boolean = true) {
        mutable.value = ComposerState(active, content(active), pending.any { it.owner == active })
        if (!save) return
        var remaining = 32_768
        var overflow = false
        val texts = linkedMapOf<String, String>()
        // Keep the active session first and other sessions in most-recent order.
        for (id in listOf(active) + byId.keys.toList().asReversed()) {
            if (id in texts) continue
            val text = byId[id]?.text?.takeIf(String::isNotEmpty) ?: continue
            if (id.length > 256 || texts.size >= 64 || text.length > remaining - id.length) {
                overflow = true
                continue
            }
            texts[id] = text
            remaining -= id.length + text.length
        }
        persist(DraftSnapshot(active.takeIf { it.length <= 256 }.orEmpty(), texts.entries.reversed().associate { it.toPair() }))
        if (overflow && !limited) onLimited()
        limited = overflow
    }
}
