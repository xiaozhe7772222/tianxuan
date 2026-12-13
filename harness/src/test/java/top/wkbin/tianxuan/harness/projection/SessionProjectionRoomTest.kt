package top.wkbin.tianxuan.harness.projection

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.common.logging.AppLogger
import top.wkbin.tianxuan.core.common.logging.SensitiveDataRedactor
import top.wkbin.tianxuan.core.database.*
import top.wkbin.tianxuan.harness.*
import top.wkbin.tianxuan.harness.effects.ToolRecoveryNotice
import top.wkbin.tianxuan.harness.session.SessionTreeStore

/** Completed-turn observer only. Disk-backed Room, synthetic messages; no provider or tool runs. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SessionProjectionRoomTest {
    private val id = "projection-room"
    private val dbName = "projection-test-" + UUID.randomUUID()
    private lateinit var db: AppDatabase
    private lateinit var store: SessionTreeStore
    private lateinit var repo: HarnessRuntimeRepository
    private lateinit var sessions: HarnessSessionRepository
    private lateinit var logger: AppLogger
    private val registry = SessionProjectionRegistry(Json).also {
        it.register(SessionStatsProjection)
        it.register(SessionTurnOutlineProjection)
        it.register(PlanModeProjection)
    }

    private fun reopen() {
        if (::db.isInitialized) db.close()
        val context = ApplicationProvider.getApplicationContext<Context>()
        db = Room.databaseBuilder(context, AppDatabase::class.java, dbName).allowMainThreadQueries().build()
        sessions = RoomHarnessSessionRepository(db.harnessSessionDao())
        repo = RoomHarnessRuntimeRepository(db.harnessRuntimeDao())
        logger = AppLogger(context, SensitiveDataRedactor { it })
        store = SessionTreeStore(repo, Json, logger)
    }

    @Before fun start() = runBlocking {
        reopen()
        sessions.upsert(HarnessSessionEntity(id, "test", 1, 1, null, workspace = "/workspace/test"))
    }

    @After fun close() {
        if (::db.isInitialized) db.close()
        ApplicationProvider.getApplicationContext<Context>().deleteDatabase(dbName)
    }

    private fun stats() = checkNotNull(registry.viewOf<SessionStatsProjection.StatsTotals>(id, SessionStatsProjection.key))
    private fun outline() = checkNotNull(registry.viewOf<List<SessionTurnOutlineProjection.TurnOutlineEntry>>(id, SessionTurnOutlineProjection.key))
    private fun pending() = checkNotNull(registry.stateOf<SessionStatsProjection.StatsState>(id, SessionStatsProjection.key)).pendingToolCalls
    private fun plan() = registry.viewOf<PlanModeProjection.PlanProjection>(id, PlanModeProjection.key)
    private suspend fun refresh() = registry.refreshCompletedSession(id, sessions, store)
    private suspend fun append(vararg messages: HarnessMessage) {
        messages.forEach { store.append(id, it) }
    }

    private val u1 = UserMessage("u1", 1, "same")
    private val u2 = u1.copy(id = "u2")
    private val a1 = AssistantText("a1", 2, "first")
    private val a2 = AssistantText("a2", 2, "second")
    private val call = ToolCall("a", 3, HarnessTool.READ, buildJsonObject { put("path", "test.txt") })
    private val waiting = ToolResult("wait", 4, call.id, false, "wait", awaitingApproval = true)
    private val success = ToolResult("done", 5, call.id, true, "ok")

    @Test fun overlappingSnapshotsCountEachTurnOnceAfterReopen() = runBlocking {
        append(u1, a1)
        refresh()
        assertEquals(1, stats().turns)
        append(u2, a2)
        reopen()
        refresh()
        assertEquals(2, stats().turns)
        assertEquals(2, stats().steps)
        refresh()
        assertEquals(2, stats().turns)
        assertEquals(listOf(0, 2), outline().map { it.messageIndex })
        assertEquals(listOf("first", "second"), outline().map { it.responsePreview })
        assertEquals(listOf(u1, a1, u2, a2), store.load(id))
    }

    @Test fun watermarkUsesRoomLeafNotMessageCountAndObserversNeverAppend() = runBlocking {
        val marks = mutableListOf<Long>()
        registry.onChange(id, SessionStatsProjection.key) { _, seq -> marks += seq }
        append(u1)
        store.append("another", a1)
        assertTrue(store.appendRecallBlock(id, u1.id, "metadata"))
        val original = repo.listEntries(id)
        val watermark = original.last().sequence
        assertTrue(watermark > 2L)
        refresh()
        refresh()
        assertEquals(listOf(watermark), marks)
        assertEquals(listOf(0), outline().map { it.messageIndex })
        assertEquals(original, repo.listEntries(id))
    }

    @Test fun rewindEqualLengthForkAndEmptyLaneReplaceRatherThanExtend() = runBlocking {
        append(u1, a1, u2, a2)
        refresh()
        store.moveTo(id, a1.id)
        refresh()
        assertEquals(1, stats().turns)
        assertEquals("first", outline().single().responsePreview)
        val fork = a1.copy(id = "fork", text = "other")
        store.moveTo(id, u1.id)
        append(fork)
        refresh()
        assertEquals("other", outline().single().responsePreview)
        store.moveTo(id, null)
        refresh()
        assertEquals(0, stats().turns)
        assertTrue(outline().isEmpty())
        store.moveTo(id, a2.id)
        reopen()
        refresh()
        assertEquals(listOf(u1, a1, u2, a2), store.load(id))
        assertEquals(5, repo.listEntries(id).size)
        assertEquals(2, stats().turns)
    }

    @Test fun twoIdenticalRequestsAwaitingAndOutOfOrderReceiptsKeepTheirOwners() = runBlocking {
        val other = call.copy(id = "b")
        append(u1, call, other, waiting, success.copy(id = "other-ok", toolCallId = "b"))
        reopen()
        refresh()
        assertEquals(setOf("a"), pending())
        assertEquals(0, stats().toolFailures)
        assertEquals(1, stats().toolSuccesses)
        append(success, success.copy(id = "dup"), waiting.copy(id = "late"), a1)
        refresh()
        assertTrue(pending().isEmpty())
        assertEquals(2, stats().toolCalls)
        assertEquals(2, stats().toolSuccesses)
        assertEquals(0, stats().toolFailures)
        assertEquals(9, repo.listEntries(id).size)
    }

    @Test fun interruptedUnknownIsNeitherConfirmedFailureNorSuccess() = runBlocking {
        val notice = ToolRecoveryNotice.OUTCOME_UNKNOWN.result("unknown", 8, call.id)
        append(u1, call, notice)
        reopen()
        refresh()
        assertEquals(1, stats().toolCalls)
        assertEquals(0, stats().toolFailures)
        assertEquals(0, stats().toolSuccesses)
        assertTrue(pending().isEmpty())
        assertEquals(listOf(call, notice), store.readWithRelated(id, notice.id))
    }

    @Test fun malformedTailMustNotPublishAPartialSnapshot() = runBlocking {
        append(u1, a1)
        refresh()
        val old = stats()
        append(u2)
        repo.appendToLane(id, "main", HarnessEntryEntity(
            id = "invalid", sessionId = id, parentId = u2.id, createdAt = 9, entryType = "message", payloadJson = "{",
        ))
        val failed = runCatching { refresh() }.exceptionOrNull()
        assertTrue("bad message should reject this refresh", failed is IllegalStateException)
        assertSame(old, stats())
        assertEquals(4, repo.listEntries(id).size)
    }

    @Test fun cancelledMetadataReadCannotPublishOrInventAHeader() = runBlocking {
        append(u1)
        val cancelled = CancellationException("cancel read")
        val failing = object : HarnessSessionRepository by sessions {
            override suspend fun findById(id: String): HarnessSessionEntity? = throw cancelled
        }
        val error = runCatching { registry.refreshCompletedSession(id, failing, store) }.exceptionOrNull()
        assertSame(cancelled, error)
        assertNull(registry.stateOf<Any>(id, SessionStatsProjection.key))
        assertEquals(listOf(u1), store.load(id))
    }

    @Test fun missingLaneOrDeletedHeaderDoesNotMaterializeAnything() = runBlocking {
        refresh()
        assertNull(repo.findLane(id, "main"))
        assertNull(registry.stateOf<Any>(id, SessionStatsProjection.key))
        append(u1)
        sessions.deleteSession(id)
        refresh()
        assertNull(registry.stateOf<Any>(id, SessionStatsProjection.key))
        assertEquals(1, repo.listEntries(id).size)
    }

    @Test fun failedReadKeepsThePreviousFrameAndOriginalHistory() = runBlocking {
        append(u1, a1)
        refresh()
        val old = stats()
        append(u2, a2)
        val failing = object : HarnessRuntimeRepository by repo {
            override suspend fun branchTail(sessionId: String, leafId: String?, limit: Int): List<HarnessEntryEntity> =
                error("synthetic storage error")
        }
        val bad = SessionTreeStore(failing, Json, logger)
        val error = runCatching { registry.refreshCompletedSession(id, sessions, bad) }.exceptionOrNull()
        assertEquals("synthetic storage error", error?.message)
        assertSame(old, stats())
        refresh()
        assertEquals(2, stats().turns)
        assertEquals(listOf(u1, a1, u2, a2), store.load(id))
    }

    @Test fun truncatedWindowDoesNotInventPlanStateOrDeleteOlderText() = runBlocking {
        val planCall = call.copy(id = "plan", rawToolName = "plan", args = buildJsonObject { put("action", "replace_active") })
        append(u1, planCall, u2)
        refresh()
        assertEquals(true, plan()?.active)
        val changes = mutableListOf<Any?>()
        registry.onChange(id, PlanModeProjection.key) { value, _ -> changes += value }
        // Populate immutable parents directly to avoid 600 extra lane updates.
        var parent = u2.id
        repeat(SessionTreeStore.MAX_LIVE_ENTRIES) { n ->
            val msg = if (n % 2 == 0) u1.copy(id = "user-$n") else a1.copy(id = "answer-$n")
            db.harnessRuntimeDao().insertEntry(HarnessEntryEntity(
                id = msg.id, sessionId = id, parentId = parent, createdAt = n.toLong(), entryType = "message",
                payloadJson = Json.encodeToString(HarnessMessage.serializer(), msg),
            ))
            parent = msg.id
        }
        store.moveTo(id, parent)
        reopen()
        refresh()
        assertEquals(SessionTreeStore.MAX_LIVE_ENTRIES / 2, stats().turns)
        assertEquals(0, outline().first().messageIndex)
        assertEquals(SessionTreeStore.MAX_LIVE_ENTRIES - 2, outline().last().messageIndex)
        assertNull(plan())
        assertEquals(listOf<Any?>(null), changes)
        assertEquals(u1, store.read(id, u1.id))
        assertEquals(SessionTreeStore.MAX_LIVE_ENTRIES + 3, repo.listEntries(id).size)
        store.moveTo(id, u2.id)
        refresh()
        assertEquals(true, plan()?.active)
    }

    @Test fun singleSnapshotControlDoesNotChangeStoredTextOrCallDetails() = runBlocking {
        append(u1, call, success, a1)
        val before = repo.listEntries(id)
        refresh()
        assertEquals(1, stats().turns)
        assertEquals(1, stats().toolSuccesses)
        assertEquals("first", outline().single().responsePreview)
        assertEquals(before, repo.listEntries(id))
        reopen()
        assertEquals(listOf(u1, call, success, a1), store.load(id))
    }
}
