package top.wkbin.tianxuan.core.database

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 真实 Room（in-memory）上的持久化事务集成测试：
 * 覆盖 entry tree 事务原子性、并发 append 的 leaf 重接、branch 投影与级联删除。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class HarnessRuntimeRepositoryIntegrationTest {

    private lateinit var database: AppDatabase
    private lateinit var dao: HarnessRuntimeDao
    private lateinit var repository: HarnessRuntimeRepository

    @Before
    fun setUp() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        database = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java)
            .allowMainThreadQueries()
            .build()
        dao = database.harnessRuntimeDao()
        repository = RoomHarnessRuntimeRepository(dao, HarnessBlobStore(context))
    }

    @After
    fun tearDown() {
        database.close()
    }

    private fun entry(id: String, sessionId: String, parentId: String?) = HarnessEntryEntity(
        id = id,
        sessionId = sessionId,
        parentId = parentId,
        createdAt = System.nanoTime(),
        entryType = "message",
        customType = "user",
        payloadJson = "{}",
    )

    private fun lane(sessionId: String, name: String = "main", leafId: String? = null, currentOperationId: String? = null) = HarnessLaneEntity(
        sessionId = sessionId,
        name = name,
        leafId = leafId,
        currentOperationId = currentOperationId,
        updatedAt = System.currentTimeMillis(),
    )

    private fun operation(id: String, sessionId: String, status: String = "running") = HarnessOperationEntity(
        id = id,
        sessionId = sessionId,
        laneName = "main",
        kind = "run",
        status = status,
        phase = "checkpoint",
        startedAt = 0L,
        updatedAt = 0L,
        startLeafId = null,
        stateJson = "{}",
    )

    @Test
    fun `settleEffect atomically writes entry usage operation and lane`() = runBlocking {
        val sessionId = "s1"
        val op = operation("op-1", sessionId)
        dao.acceptOperation(entry("e1", sessionId, null), lane(sessionId, leafId = "e1", currentOperationId = op.id), op)

        val usage = HarnessUsageEntity(
            id = "u1", sessionId = sessionId, operationId = "op-1", entryId = "e2",
            provider = "deepseek", modelId = "deepseek-chat",
            inputTokens = 100, outputTokens = 40, createdAt = 1L,
        )
        repository.settleEffect(
            entry = entry("e2", sessionId, "e1"),
            usage = usage,
            operation = op.copy(status = "running", phase = "provider_settled"),
            lane = lane(sessionId, leafId = "e2", currentOperationId = "op-1"),
        )

        assertEquals("e2", repository.findLane(sessionId, "main")!!.leafId)
        assertNotNull(repository.findOperation("op-1"))
        assertEquals(2, repository.listEntries(sessionId).size)
        assertEquals(1, repository.listUsage(sessionId).size)
        assertEquals("provider_settled", repository.findOperation("op-1")!!.phase)
    }

    @Test
    fun `settleEffect rejects a stale owner without restoring its row or publishing an entry`() = runBlocking {
        val sessionId = "stale-effect"
        val old = operation("old", sessionId)
        val oldLane = lane(sessionId, leafId = "start", currentOperationId = old.id)
        dao.acceptOperation(entry("start", sessionId, null), oldLane, old)
        dao.finishOperation(
            HarnessLaneResultEntity(sessionId, "main", old.id, "aborted", null, null, 10L),
            oldLane.copy(currentOperationId = null),
        )
        val next = oldLane.copy(currentOperationId = "new")
        dao.beginOperation(next, operation("new", sessionId))

        val late = runCatching {
            dao.settleEffect(entry("late", sessionId, "start"), null, old, oldLane.copy(leafId = "late"))
        }
        assertTrue(late.exceptionOrNull() is IllegalStateException)
        assertEquals(next, dao.findLane(sessionId, "main"))
        assertNull(dao.findOperation(old.id))
        assertEquals(listOf("start"), repository.listEntries(sessionId).map { it.id })
    }

    @Test
    fun `finishing a run preserves legacy next turn messages but clears its steering prompts`() = runBlocking {
        val session = "old-queue"
        val old = operation("previous", session)
        val active = lane(session, currentOperationId = old.id)
        repository.beginOperation(active, old)
        val pending = HarnessQueueItemEntity("next", session, "main", old.id, "next_run", 1L, "{}")
        repository.enqueue(pending)
        repository.enqueue(pending.copy(id = "steer", queueType = "steer"))
        repository.enqueue(pending.copy(id = "follow", queueType = "follow_up"))

        repository.finishOperation(
            HarnessLaneResultEntity(session, "main", old.id, "completed", null, null, 2L),
            active.copy(currentOperationId = null),
        )
        assertEquals(listOf(pending.copy(operationId = null)), repository.listAllQueues(session, "main"))
    }

    @Test
    fun `a withdrawn or foreign queued message cannot take over an existing run`() = runBlocking {
        val session = "queue-rollback"
        val old = operation("previous", session)
        val active = lane(session, currentOperationId = old.id)
        repository.beginOperation(active, old)
        val pending = HarnessQueueItemEntity("next", session, "main", old.id, "next_run", 1L, "{}")
        val other = pending.copy(id = "elsewhere", sessionId = "other", operationId = null)
        repository.enqueue(pending)
        repository.enqueue(other)
        val replacement = operation("replacement", session)
        val target = active.copy(leafId = "accepted", currentOperationId = replacement.id)
        suspend fun admit(queueId: String) {
            repository.takeOverRun(
                active,
                HarnessLaneResultEntity(session, "main", old.id, "aborted", null, null, 2L),
                target, replacement, entry("accepted", session, null), queueId,
            )
        }

        for (id in listOf("withdrawn", other.id)) {
            assertTrue(runCatching { admit(id) }.exceptionOrNull() is IllegalStateException)
            assertEquals(active, repository.findLane(session, "main"))
            assertEquals(old, repository.findOperation(old.id))
            assertNull(repository.findOperation(replacement.id))
            assertTrue(repository.listEntries(session).isEmpty())
            assertEquals(listOf(pending), repository.listAllQueues(session, "main"))
            assertEquals(listOf(other), repository.listAllQueues("other", "main"))
        }

        admit(pending.id)
        assertNull(repository.findOperation(old.id))
        assertEquals(target, repository.findLane(session, "main"))
        assertTrue(repository.listAllQueues(session, "main").isEmpty())
        val duplicate = runCatching {
            repository.consumeQueued(pending.id, entry("duplicate", session, "accepted"), target.copy(leafId = "duplicate"))
        }
        assertTrue(duplicate.exceptionOrNull() is IllegalStateException)
        assertEquals(listOf("accepted"), repository.listEntries(session).map { it.id })
    }

    @Test
    fun `stale checkpoints and effects do not overwrite a new owner or a newer leaf`() = runBlocking {
        val session = "stale-checkpoint"
        val previous = operation("previous", session)
        val active = operation("new", session)
        val current = lane(session, leafId = "first", currentOperationId = active.id)
        dao.upsertOperation(previous)
        repository.acceptOperation(entry("first", session, null), current, active)
        val stale = runCatching { repository.saveOperation(previous.copy(status = "suspended")) }
        assertTrue(stale.exceptionOrNull() is IllegalStateException)
        val effect = runCatching {
            repository.settleEffect(entry("second", session, null), null, active, current.copy(leafId = "second"))
        }
        assertTrue(effect.exceptionOrNull() is IllegalStateException)
        val foreign = runCatching {
            repository.finishOperation(
                HarnessLaneResultEntity("other", "main", active.id, "aborted", null, null, 2L),
                lane("other"),
            )
        }
        assertTrue(foreign.exceptionOrNull() is IllegalStateException)
        assertEquals(active, repository.findOperation(active.id))
        assertEquals(previous, repository.findOperation(previous.id))
        assertEquals(current, repository.findLane(session, "main"))
        assertEquals(listOf("first"), repository.listEntries(session).map { it.id })
    }

    @Test
    fun `appendToLane rebases concurrent stale leaf writes into a chain`() = runBlocking {
        val sessionId = "s2"
        repository.ensureLane(sessionId, "main")

        // Two coroutines append from the same stale parent; both should succeed as a linear chain.
        val results = (1..2).map { index ->
            async(Dispatchers.IO) {
                runCatching {
                    repository.appendToLane(sessionId, "main", entry("race-$index", sessionId, null))
                }
            }
        }.awaitAll()

        assertEquals("并发 append 都应成功（落后的 parent 会接到当前 leaf）", 2, results.count { it.isSuccess })
        results.forEachIndexed { index, result ->
            assertTrue("append #$index failed: ${result.exceptionOrNull()?.message}", result.isSuccess)
        }
        val leaf = repository.findLane(sessionId, "main")!!.leafId
        val branch = repository.branch(sessionId, leaf)
        assertEquals(2, branch.size)
        assertEquals(branch[0].id, branch[1].parentId)
    }

    @Test
    fun `branch projects only ancestors of lane leaf`() = runBlocking {
        val sessionId = "s3"
        // 直接插入 entries 构成分叉树（b 与 leaf 同为 root 的子节点）：
        // lane 分支/回退不经过 appendToLane 的单叉守卫，此处模拟已有分叉历史。
        val root = entry("root", sessionId, null)
        val a = entry("a", sessionId, "root")
        val b = entry("b", sessionId, "root")
        val leaf = entry("leaf", sessionId, "b")
        listOf(root, a, b, leaf).forEach { dao.insertEntry(it) }

        // lane 指向 leaf → 投影 root→b→leaf（a 在另一分支，不出现）
        repository.moveLane(sessionId, "main", "leaf")
        assertEquals(listOf("root", "b", "leaf"), repository.branch(sessionId, "leaf").map { it.id })

        // lane 移动到 b → 投影 root→b（回退丢弃 leaf 但历史保留）
        repository.moveLane(sessionId, "main", "b")
        assertEquals(listOf("root", "b"), repository.branch(sessionId, "b").map { it.id })
        assertEquals(4, repository.listEntries(sessionId).size)
    }

    @Test
    fun `branch tail and latest typed entry are bounded inside Room`() = runBlocking {
        val sessionId = "s-tail"
        var parentId: String? = null
        repeat(10) { index ->
            val type = if (index == 4) "compaction" else "message"
            val next = entry("e$index", sessionId, parentId).copy(entryType = type)
            dao.insertEntry(next)
            parentId = next.id
        }

        assertEquals(listOf("e7", "e8", "e9"), repository.branchTail(sessionId, "e9", 3).map { it.id })
        assertEquals("e4", repository.latestBranchEntryOfType(sessionId, "e9", "compaction")?.id)
    }

    @Test
    fun `branchWindow returns entries at or above sequence plus recall contexts`() = runBlocking {
        val sessionId = "s-window"
        var parentId: String? = null
        repeat(10) { index ->
            val type = when (index) {
                1 -> "recall_context"
                4 -> "compaction"
                else -> "message"
            }
            val next = entry("e$index", sessionId, parentId).copy(entryType = type)
            dao.insertEntry(next)
            parentId = next.id
        }

        val all = repository.branch(sessionId, "e9")
        val e4Seq = all.first { it.id == "e4" }.sequence
        val window = repository.branchWindow(sessionId, "e9", e4Seq)

        assertEquals(listOf("e1", "e4", "e5", "e6", "e7", "e8", "e9"), window.map { it.id })
    }

    @Test
    fun `branch search and indexed read stay on active branch and treat wildcards literally`() = runBlocking {
        val sessionId = "s-search"
        val root = entry("root", sessionId, null).copy(payloadJson = "literal 100% complete")
        val active = entry("active", sessionId, "root").copy(payloadJson = "active needle")
        val abandoned = entry("abandoned", sessionId, "root").copy(payloadJson = "abandoned needle")
        listOf(root, active, abandoned).forEach { dao.insertEntry(it) }

        assertEquals(listOf("active"), repository.searchBranch(sessionId, "active", "needle", 10).map { it.id })
        assertEquals(listOf("root"), repository.searchBranch(sessionId, "active", "100%", 10).map { it.id })
        assertEquals("active", repository.branchEntryAt(sessionId, "active", 1)?.id)
        assertNull(repository.branchEntryAt(sessionId, "active", 2))
    }

    @Test
    fun `finishOperation clears lane pointer and removes operation row`() = runBlocking {
        val sessionId = "s4"
        val op = operation("op-4", sessionId)
        dao.acceptOperation(entry("e1", sessionId, null), lane(sessionId, leafId = "e1", currentOperationId = "op-4"), op)

        repository.finishOperation(
            HarnessLaneResultEntity(sessionId, "main", "op-4", "completed", "e1", null, 2L),
            lane(sessionId, leafId = "e1", currentOperationId = null),
        )

        assertNull(repository.findOperation("op-4"))
        assertNull(repository.findLane(sessionId, "main")!!.currentOperationId)
        assertTrue(repository.listActiveOperations(sessionId).isEmpty())
    }

    @Test
    fun `deleteSessionData cascades across all runtime tables`() = runBlocking {
        val sessionId = "s5"
        val op = operation("op-5", sessionId)
        dao.acceptOperation(entry("e1", sessionId, null), lane(sessionId, leafId = "e1", currentOperationId = "op-5"), op)
        dao.insertUsage(
            HarnessUsageEntity(id = "u5", sessionId = sessionId, operationId = "op-5", entryId = null, provider = null, modelId = null, createdAt = 1L),
        )
        dao.insertQueueItem(
            HarnessQueueItemEntity(id = "q5", sessionId = sessionId, laneName = "main", operationId = "op-5", queueType = "next_run", createdAt = 1L, payloadJson = "{}"),
        )

        repository.deleteSessionData(sessionId)

        assertTrue(repository.listEntries(sessionId).isEmpty())
        assertTrue(repository.listUsage(sessionId).isEmpty())
        assertTrue(repository.listQueue(sessionId, "main", "next_run").isEmpty())
        assertNull(repository.findLane(sessionId, "main"))
        assertNull(repository.findOperation("op-5"))
    }

    @Test
    fun `consumeQueued atomically removes item and appends entry`() = runBlocking {
        val sessionId = "s6"
        repository.ensureLane(sessionId, "main")
        val queueItem = HarnessQueueItemEntity(
            id = "q6", sessionId = sessionId, laneName = "main", operationId = null,
            queueType = "next_run", createdAt = 1L, payloadJson = "{}",
        )
        dao.insertQueueItem(queueItem)

        val entry = entry("consumed", sessionId, null)
        repository.consumeQueued(queueItem.id, entry, lane(sessionId, leafId = "consumed"))

        assertTrue(repository.listQueue(sessionId, "main", "next_run").isEmpty())
        assertEquals(1, repository.listEntries(sessionId).size)
        assertEquals("consumed", repository.findLane(sessionId, "main")!!.leafId)
    }

    @Test
    fun `large payload offloads to sandbox file and transparently restores on query`() = runBlocking {
        val sessionId = "session-large-test"
        repository.ensureLane(sessionId, "main")

        // 构造一个 120KB 的超大文本（远超 48KB 阈值）
        val largeText = "A".repeat(120 * 1024)
        val largeEntry = entry("large-1", sessionId, null).copy(payloadJson = largeText)

        repository.appendToLane(sessionId, "main", largeEntry)

        // 验证 DAO 数据库中存储的是引用指针而非 120KB 大文本
        val rawInDb = dao.listEntries(sessionId).first()
        assertTrue(rawInDb.payloadJson.startsWith(HarnessBlobStore.BLOB_PREFIX))

        // 验证 Repository 查询时自动透明解引用并还原完整大文本
        val restoredFromRepo = repository.listEntries(sessionId).first()
        assertEquals(largeText, restoredFromRepo.payloadJson)

        // 验证分支树查询也透明还原
        val branchList = repository.branch(sessionId, "large-1")
        assertEquals(1, branchList.size)
        assertEquals(largeText, branchList.first().payloadJson)

        // 验证删除会话时级联清理外置沙箱文件
        repository.deleteSessionData(sessionId)
        assertTrue(repository.listEntries(sessionId).isEmpty())
    }

    @Test
    fun `duplicate entry id does not throw UNIQUE constraint exception and safely resolves unique id`() = runBlocking {
        val sessionId = "session-duplicate-id-test"
        repository.ensureLane(sessionId, "main")

        // 第一次追加 ID 为 "call_0" 的 entry
        val entry1 = entry("call_0", sessionId, null).copy(payloadJson = "{\"call\":\"first\"}")
        repository.appendToLane(sessionId, "main", entry1)

        val laneAfterFirst = repository.findLane(sessionId, "main")!!
        assertEquals("call_0", laneAfterFirst.leafId)

        // 模拟另一轮再次生成同名 ID "call_0"，内容不同
        val entry2 = entry("call_0", sessionId, laneAfterFirst.leafId).copy(payloadJson = "{\"call\":\"second\"}")
        repository.appendToLane(sessionId, "main", entry2)

        val laneAfterSecond = repository.findLane(sessionId, "main")!!
        assertTrue("Second entry must have acquired a unique suffix", laneAfterSecond.leafId!!.startsWith("call_0_"))

        // 两条记录均成功安全落库，树链接不断裂
        val entries = repository.listEntries(sessionId)
        assertEquals(2, entries.size)
        assertEquals("call_0", entries[0].id)
        assertEquals(laneAfterSecond.leafId, entries[1].id)
        assertEquals("call_0", entries[1].parentId)
    }

    @Test
    fun `idempotent identical entry write safely preserves single entry without crash`() = runBlocking {
        val sessionId = "session-idempotent-test"
        repository.ensureLane(sessionId, "main")

        val entry = entry("idempotent_1", sessionId, null).copy(payloadJson = "{\"text\":\"hello\"}")
        repository.appendToLane(sessionId, "main", entry)

        // 重复插入完全相同的 entry（如恢复重试场景）
        repository.appendToLane(sessionId, "main", entry)

        val entries = repository.listEntries(sessionId)
        assertEquals(1, entries.size)
        assertEquals("idempotent_1", entries.first().id)
    }

    @Test
    fun `appendEntry rolls back lane when insert is ignored for conflicting id`() = runBlocking {
        val sessionId = "session-ignore-conflict"
        repository.ensureLane(sessionId, "main")
        repository.appendToLane(sessionId, "main", entry("root", sessionId, null).copy(payloadJson = "{\"a\":1}"))

        // Simulate a race / missed rename: another row already owns this primary key.
        dao.insertEntry(entry("child", "other-session", null).copy(payloadJson = "{\"hijacked\":true}"))

        val leafBefore = repository.findLane(sessionId, "main")!!.leafId
        val failed = runCatching {
            dao.appendEntry(
                entry("child", sessionId, leafBefore).copy(payloadJson = "{\"a\":2}"),
                lane(sessionId, leafId = "child"),
            )
        }
        assertTrue("Conflicting IGNORE must abort the transaction", failed.isFailure)
        assertEquals(leafBefore, repository.findLane(sessionId, "main")!!.leafId)
        assertEquals("other-session", dao.findEntry("child")!!.sessionId)
    }

    @Test
    fun `local offset day buckets split a UTC day without loading payloads`() = runBlocking {
        val sessionId = "stats-daily"
        val shanghaiOffsetMs = 8L * 60 * 60 * 1000
        // UTC 2026-09-17 15:00 → 上海 23:00（17 日）；UTC 16:00 → 上海次日 00:00。
        val utcSep17Afternoon = java.time.Instant.parse("2026-09-17T15:00:00Z").toEpochMilli()
        val utcSep17Evening = java.time.Instant.parse("2026-09-17T16:00:00Z").toEpochMilli()
        assertEquals(utcSep17Afternoon / 86_400_000L, utcSep17Evening / 86_400_000L)

        dao.insertEntry(entry("user-1", sessionId, null).copy(createdAt = utcSep17Afternoon))
        dao.insertEntry(entry("asst-1", sessionId, "user-1").copy(createdAt = utcSep17Evening, customType = "assistant"))

        // Robolectric SQLite 未编 JSON1，这里只验证与 DAO 相同的本地日切表达式。
        val db = database.openHelper.readableDatabase
        db.query(
            "SELECT CAST((createdAt + ?) / 86400000 AS INTEGER) AS d, COUNT(*) FROM harness_entries GROUP BY d ORDER BY d",
            arrayOf(shanghaiOffsetMs.toString()),
        ).use { cursor ->
            val days = mutableListOf<Long>()
            while (cursor.moveToNext()) days += cursor.getLong(0)
            assertEquals("Shanghai offset must split the UTC day", 2, days.size)
            assertEquals((utcSep17Afternoon + shanghaiOffsetMs) / 86_400_000L, days[0])
            assertEquals((utcSep17Evening + shanghaiOffsetMs) / 86_400_000L, days[1])
        }
        db.query(
            "SELECT COUNT(DISTINCT CAST(createdAt / 86400000 AS INTEGER)) FROM harness_entries",
        ).use { cursor ->
            assertTrue(cursor.moveToFirst())
            assertEquals("UTC grouping would keep both rows on one day", 1, cursor.getInt(0))
        }
    }
}
