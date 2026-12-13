package top.wkbin.tianxuan.harness.projection

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import org.junit.Assert.*
import org.junit.Test
import top.wkbin.tianxuan.harness.*
import top.wkbin.tianxuan.harness.session.SessionTreeStore

class SessionProjectionWindowTest {
    private val header = ProjectionSessionMeta("synthetic", 0)
    private fun registry() = SessionProjectionRegistry(Json).also {
        it.register(SessionStatsProjection)
        it.register(SessionTurnOutlineProjection)
    }
    private val first = listOf<HarnessMessage>(UserMessage("u1", 1, "one"), AssistantText("a1", 2, "first"))
    private val second = listOf<HarnessMessage>(UserMessage("u2", 3, "two"), AssistantText("a2", 4, "second"))
    private fun SessionProjectionRegistry.replace(messages: List<HarnessMessage>, seq: Long) =
        replaceSnapshot(header, SessionTreeStore.ProjectionWindow(messages, seq))
    private fun SessionProjectionRegistry.stats() =
        checkNotNull(viewOf<SessionStatsProjection.StatsTotals>(header.id, SessionStatsProjection.key))
    private fun SessionProjectionRegistry.outline() =
        checkNotNull(viewOf<List<SessionTurnOutlineProjection.TurnOutlineEntry>>(header.id, SessionTurnOutlineProjection.key))

    @Test fun snapshotsAndDeltasAgreeWithoutReplayingOverlaps() {
        val snapshots = registry()
        val watermarks = mutableListOf<Long>()
        snapshots.onChange(header.id, SessionStatsProjection.key) { _, seq -> watermarks += seq }
        snapshots.replace(first, 5)
        snapshots.replace(first + second, 18)
        snapshots.replace(first + second, 18)
        val delta = registry()
        delta.drive(header.id, header, first)
        delta.drive(header.id, header, second)
        assertEquals(delta.stats(), snapshots.stats())
        assertEquals(2, snapshots.stats().turns)
        assertEquals(listOf(0, 2), snapshots.outline().map { it.messageIndex })
        assertEquals(listOf(5L, 18L), watermarks)
        snapshots.replace(second, 4)
        assertEquals(1, snapshots.stats().turns)
        assertEquals("two", snapshots.outline().single().promptPreview)
        snapshots.replace(first, 2)
        assertEquals("one", snapshots.outline().single().promptPreview)
        snapshots.replace(emptyList(), -1)
        assertEquals(0, snapshots.stats().turns)
        assertTrue(snapshots.outline().isEmpty())
        snapshots.removeSession(header.id)
        assertNull(snapshots.stateOf<Any>(header.id, SessionStatsProjection.key))
    }

    @Test fun identicalOperationsHaveDistinctIdsAndOnlyTerminalReceiptsCount() {
        val registry = registry()
        val a = ToolCall("a", 2, HarnessTool.READ, buildJsonObject {})
        val b = a.copy(id = "b")
        val wait = ToolResult("wait", 3, a.id, false, "pending", awaitingApproval = true)
        val done = ToolResult("done", 4, b.id, true, "ok")
        val failed = ToolResult("fail", 5, a.id, false, "cancelled")
        val prefix = first + listOf(a, b, wait, done)
        registry.replace(prefix, 10)
        assertEquals(2, registry.stats().toolCalls)
        assertEquals(1, registry.stats().toolSuccesses)
        assertEquals(0, registry.stats().toolFailures)
        assertEquals(setOf("a"), registry.stateOf<SessionStatsProjection.StatsState>(header.id, "sessionStats")?.pendingToolCalls)
        registry.replace(prefix + listOf(failed, failed.copy(id = "duplicate"), done.copy(id = "late")) + second, 20)
        assertEquals(1, registry.stats().toolFailures)
        assertEquals(1, registry.stats().toolSuccesses)
        assertEquals(listOf(0, 9), registry.outline().map { it.messageIndex })
        registry.replace(listOf(done), 10)
        assertEquals(0, registry.stats().toolSuccesses)
    }
    @Test fun callbacksObserveWholeFramesAndAnIdenticalReentrantRefreshDoesNotConsumeDelivery() {
        val registry = registry()
        val observations = mutableListOf<Pair<Int, Int>>()
        var reentered = false
        registry.onChange(header.id, SessionStatsProjection.key) { _, _ ->
            observations += registry.stats().turns to registry.outline().size
            if (!reentered) {
                reentered = true
                registry.replace(first, 8)
            }
        }
        val heard = mutableListOf<Long>()
        val stop = registry.onChange(header.id, SessionStatsProjection.key) { _, seq -> heard += seq }
        registry.replace(first, 8)
        stop()
        registry.replace(first + second, 14)
        assertEquals(listOf(1 to 1, 2 to 2), observations)
        assertEquals(listOf(8L), heard)
    }

    @Test fun supersededFrameDoesNotDeliverAStaleResultAfterReentrantReplacement() {
        val registry = registry()
        registry.onChange(header.id, SessionStatsProjection.key) { _, seq ->
            if (seq == 8L) registry.replace(first + second, 20)
        }
        val heard = mutableListOf<Long>()
        registry.onChange(header.id, SessionStatsProjection.key) { _, seq -> heard += seq }
        registry.replace(first, 8)
        assertEquals(listOf(20L), heard)
        assertEquals(2, registry.stats().turns)
        assertEquals(2, registry.outline().size)
    }

    @Test fun aFailedFoldIsNotPublishedAndDoesNotAdvanceOtherUnits() {
        val registry = registry()
        registry.register(object : ProjectionDefinition<String, Int> {
            override val key = "synthetic-failure"
            override fun init(header: ProjectionSessionMeta, inheritedEventCount: Int) = 0
            override fun apply(state: Int, event: HarnessMessage): Int {
                check(event.id != "u2") { "synthetic fold error" }
                return state + 1
            }
            override fun view(state: Int) = state
        })
        val marks = mutableListOf<Long>()
        registry.onChange(header.id, SessionStatsProjection.key) { _, seq -> marks += seq }
        registry.replace(first, 2)
        val stats = registry.stats()
        val outline = registry.outline()
        val error = runCatching { registry.replace(first + second, 4) }.exceptionOrNull()
        assertEquals("synthetic fold error", error?.message)
        assertSame(stats, registry.stats())
        assertSame(outline, registry.outline())
        assertEquals(2, registry.viewOf<Int>(header.id, "synthetic-failure"))
        assertEquals(listOf(2L), marks)
    }

    @Test fun concurrentIndependentDeltasDoNotLoseRowsOrSplitTheFrame() {
        val registry = registry()
        val executor = java.util.concurrent.Executors.newFixedThreadPool(2)
        try {
            val tasks = (1..40).map { index ->
                executor.submit {
                    val prompt = UserMessage("prompt-$index", index.toLong(), "prompt-$index")
                    registry.drive(header.id, header, listOf(prompt))
                }
            }
            tasks.forEach { it.get(5, java.util.concurrent.TimeUnit.SECONDS) }
            assertEquals(40, registry.stats().turns)
            assertEquals(40, registry.outline().map { it.promptPreview }.toSet().size)
            assertEquals((0..39).toList(), registry.outline().map { it.messageIndex })
        } finally {
            executor.shutdownNow()
        }
    }

    @Test fun deltaAndRoomWatermarksCannotBeMixedOrAttachedToAnotherSession() {
        val registry = registry()
        assertThrows(IllegalArgumentException::class.java) { registry.drive("other", header, first) }
        val seqs = mutableListOf<Long>()
        registry.onChange(header.id, SessionStatsProjection.key) { _, seq -> seqs += seq }
        registry.drive(header.id, header, first)
        registry.drive(header.id, header, second)
        registry.replace(first, 9)
        assertThrows(IllegalStateException::class.java) { registry.drive(header.id, header, second) }
        assertEquals(listOf(1L, 3L, 9L), seqs)
        assertEquals(1, registry.stats().turns)
    }

    @Test fun unknownAndOrphanReceiptsNeverBecomeAnOrdinaryFailure() {
        val registry = registry()
        val call = ToolCall("first", 3, HarnessTool.READ, buildJsonObject {})
        val unknown = ToolResult("unconfirmed", 4, call.id, false, "unknown", metadata = mapOf("errorCode" to "TOOL_OUTCOME_UNKNOWN"))
        val orphan = unknown.copy(id = "old", toolCallId = "missing", metadata = emptyMap())
        registry.replace(listOf(orphan) + first + listOf(call, unknown, unknown.copy(id = "duplicate")), 16)
        assertEquals(1, registry.stats().toolUnknownOutcomes)
        assertEquals(0, registry.stats().toolFailures)
        assertEquals(0, registry.stats().toolSuccesses)
        assertEquals(2, registry.outline().single().stepCount)
        assertEquals(1, registry.outline().single().messageIndex)
    }
}
