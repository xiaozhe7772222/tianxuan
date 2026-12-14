package top.wkbin.tianxuan.flutter

import top.wkbin.tianxuan.core.common.logging.SensitiveDataRedactor
import top.wkbin.tianxuan.core.database.HarnessSessionEntity
import top.wkbin.tianxuan.core.database.KbDocumentEntity
import top.wkbin.tianxuan.core.model.SessionRunState
import top.wkbin.tianxuan.core.model.workflow.WorkflowDefinition
import top.wkbin.tianxuan.core.model.workflow.WorkflowRunStatus
import top.wkbin.tianxuan.core.model.workflow.WorkflowRuntimeState
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.knowledge.KnowledgeHit
import top.wkbin.tianxuan.harness.knowledge.KnowledgeReference
import top.wkbin.tianxuan.harness.knowledge.isPersonalDocument

internal typealias DeskEvent = Map<String, Any?>
internal fun deskEvent(kind: String, vararg entries: Pair<String, Any?>): DeskEvent =
    mapOf("v" to 1, "kind" to kind, *entries)

internal data class DeskIndex(val ids: Set<String>, val selected: String?, val event: DeskEvent)

/** Explicit UI-only projections. No serialization of entities, model fields, tool
 * payloads, raw events or workflow config. Text remains untrusted plain text. */
internal class DeskProjection(private val redactor: SensitiveDataRedactor) {
    private val validId = Regex("[A-Za-z0-9_.-]{1,128}")
    private val privateMarkup = Regex(
        """(?i)<\s*/?\s*(?:think(?:ing)?|reasoning(?:_content)?|analysis|scratchpad)\b|<\|(?:channel|analysis|think)\b""",
    )

    private fun safe(value: String, limit: Int): String {
        val scan = value.take(limit + 2048)
        if (privateMarkup.containsMatchIn(scan)) return "〔已隐藏非公开内容〕"
        val clean = try {
            redactor.redact(scan)
        } catch (_: Exception) {
            return "〔内容不可用〕"
        }
        if (clean.length <= limit && scan.length == value.length) return clean
        return clean.take(limit).dropLastWhile { it.isHighSurrogate() } + "…"
    }

    private fun title(value: String, fallback: String) =
        safe(value, 180).replace('\r', ' ').replace('\n', ' ').trim().ifBlank { fallback }

    fun allowedSession(row: HarnessSessionEntity) =
        row.origin == null && (row.delegationDepth ?: 0) == 0 && row.id.matches(validId)

    fun sessions(
        rows: List<HarnessSessionEntity>,
        states: Map<String, SessionRunState>,
        preferred: String?,
        foreground: String,
    ): DeskIndex {
        val relevant = rows.filter(::allowedSession)
        val selected = listOfNotNull(preferred, foreground).firstOrNull { id -> relevant.any { it.id == id } }
            ?: relevant.firstOrNull()?.id
        val page = relevant.take(120).toMutableList()
        if (selected != null && page.none { it.id == selected }) {
            page[page.lastIndex] = relevant.first { it.id == selected }
        }
        val items = page.map {
            mapOf(
                "id" to it.id, "title" to title(it.title, "未命名会话"),
                "state" to (states[it.id] ?: SessionRunState.IDLE).name, "updated" to it.updatedAt,
            )
        }
        return DeskIndex(
            page.mapTo(mutableSetOf()) { it.id }, selected,
            deskEvent("sessions", "items" to items, "selected" to selected, "total" to relevant.size),
        )
    }

    fun transcript(owner: String, messages: List<HarnessMessage>): DeskEvent {
        var remaining = 65_536
        val lines = ArrayList<DeskEvent>()
        var limited = false
        for (message in messages.asReversed()) {
            val text = when (message) {
                is UserMessage -> message.text
                is AssistantText -> message.text
                else -> continue
            }
            if (text.isBlank()) continue
            if (remaining <= 0 || lines.size >= 100) {
                limited = true
                break
            }
            val body = safe(text, minOf(remaining, 8192))
            remaining -= body.length
            val citations = if (message is AssistantText) {
                message.knowledgeSources.take(3).mapNotNull { source ->
                    if (source.source !in personal || source.chunkIndex < 0 || remaining <= 0) return@mapNotNull null
                    val quote = safe(source.excerpt, minOf(remaining, 1200))
                    remaining -= quote.length
                    mapOf("title" to title(source.name, "文档"), "index" to source.chunkIndex, "excerpt" to quote)
                }
            } else emptyList()
            lines += mapOf(
                "role" to if (message is UserMessage) "user" else "assistant",
                "text" to body, "citations" to citations,
            )
        }
        return deskEvent("transcript", "owner" to owner, "items" to lines.asReversed(), "limited" to limited)
    }

    fun documents(rows: List<KbDocumentEntity>, revision: Long): DeskIndex {
        val relevant = rows.filter { it.isPersonalDocument() && it.id.matches(validId) }
        val page = relevant.take(160)
        val items = page.map {
            mapOf("id" to it.id, "title" to title(it.name, "未命名文档"), "chunks" to it.chunkCount.coerceAtLeast(0))
        }
        return DeskIndex(
            page.mapTo(mutableSetOf()) { it.id }, null,
            deskEvent("documents", "items" to items, "total" to relevant.size, "revision" to revision),
        )
    }

    fun searchInput(query: String, documentId: String?, visible: Set<String>): String? {
        if (query.isBlank() || query.length > 4000 || query.contains("@kb:")) return null
        if (documentId == null) return query.trim()
        if (documentId !in visible) return null
        return KnowledgeReference.token(documentId) + " " + query.trim()
    }

    fun matches(hits: List<KnowledgeHit>, target: String?, revision: Long): DeskEvent = deskEvent(
        "matches", "revision" to revision,
        "items" to hits.asSequence().filter {
            (target == null || it.docId == target) && it.source in personal && it.chunkIndex >= 0
        }.take(5).map {
            mapOf("title" to title(it.docName, "未命名文档"), "index" to it.chunkIndex, "excerpt" to safe(it.text, 1600))
        }.toList(),
    )

    fun workflows(
        definitions: List<WorkflowDefinition>,
        runs: Map<String, WorkflowRuntimeState>,
        preferred: String?,
    ): DeskIndex {
        val relevant = definitions.filter { it.id.matches(validId) }
        val page = relevant.take(100)
        val selected = page.firstOrNull { it.id == preferred } ?: page.firstOrNull()
        val active = runs.values.filter {
            it.status == WorkflowRunStatus.RUNNING || it.status == WorkflowRunStatus.WAITING_APPROVAL
        }.groupBy { it.definition.id }
        val items = page.map {
            val running = active[it.id].orEmpty()
            mapOf(
                "id" to it.id, "title" to title(it.name, "未命名工作流"), "builtin" to it.isBuiltin,
                "count" to it.nodes.size, "active" to running.size,
                "pending" to running.count { run -> run.status == WorkflowRunStatus.WAITING_APPROVAL },
            )
        }
        return DeskIndex(
            page.mapTo(mutableSetOf()) { it.id }, selected?.id,
            deskEvent(
                "workflows", "items" to items, "total" to relevant.size, "selected" to selected?.id,
                "graph" to selected?.let { graph(it, active[it.id]?.singleOrNull()) },
            ),
        )
    }

    private fun graph(def: WorkflowDefinition, running: WorkflowRuntimeState?): DeskEvent? {
        if (def.nodes.size > 160 || def.edges.size > 512) return null
        val ids = def.nodes.mapIndexed { index, node -> node.id to index }.toMap()
        if (ids.size != def.nodes.size) return null
        // Never combine concurrent executions or overlay an obsolete definition.
        val live = running?.takeIf { it.definition.nodes == def.nodes && it.definition.edges == def.edges }
        val nodes = def.nodes.map { node ->
            if (node.canvasX !in 0f..100_000f || node.canvasY !in 0f..100_000f) return null
            mapOf(
                "title" to title(node.title, "未命名节点"), "type" to node.type.name,
                "x" to node.canvasX.toDouble(), "y" to node.canvasY.toDouble(),
                "state" to live?.nodeStates?.get(node.id)?.status?.name,
            )
        }
        val edges = def.edges.map { listOf(ids[it.fromNodeId] ?: return null, ids[it.toNodeId] ?: return null) }
        return mapOf("nodes" to nodes, "edges" to edges)
    }

    private companion object {
        val personal = setOf("text", "import")
    }
}
