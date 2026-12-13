package top.wkbin.tianxuan.harness.compaction

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.HarnessQueueItemEntity
import top.wkbin.tianxuan.core.database.RoomHarnessRuntimeRepository
import top.wkbin.tianxuan.core.database.task.AgentTaskEntity
import top.wkbin.tianxuan.core.database.task.AgentTaskStatus
import top.wkbin.tianxuan.harness.events.HarnessEventBus
import top.wkbin.tianxuan.harness.operation.OperationCoordinator
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.PendingMessage
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.queue.PromptQueue
import top.wkbin.tianxuan.harness.queue.PromptQueueManager

/**
 * Compaction 与持久化队列的集成测试（真实 Room）：
 * 验证压缩后上下文投影正确、旧消息可从 entry tree 找回、
 * 队列跨"进程重启"存活、并发入队顺序稳定。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class HarnessCompactionAndQueueIntegrationTest {

    private lateinit var database: AppDatabase
    private lateinit var repository: top.wkbin.tianxuan.core.database.HarnessRuntimeRepository
    private lateinit var store: top.wkbin.tianxuan.harness.session.SessionTreeStore
    private lateinit var compaction: CompactionManager
    private lateinit var queues: PromptQueueManager

    @Before
    fun setUp() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        database = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java)
            .allowMainThreadQueries()
            .build()
        repository = RoomHarnessRuntimeRepository(database.harnessRuntimeDao())
        store = top.wkbin.tianxuan.harness.session.SessionTreeStore(
            repository,
            Json,
            top.wkbin.tianxuan.core.common.logging.AppLogger(context, top.wkbin.tianxuan.core.common.logging.SensitiveDataRedactor { it }),
        )
        compaction = CompactionManager(repository, Json, store)
        queues = PromptQueueManager(repository, Json, store)
    }

    @After
    fun tearDown() {
        database.close()
    }

    private fun message(index: Int) =
        if (index % 2 == 0) UserMessage(id = "m-$index", createdAt = index.toLong(), text = "消息内容 $index")
        else AssistantText(id = "m-$index", createdAt = index.toLong(), text = "回复内容 $index")

    @Test
    fun `compaction projects summary plus retained tail`() = runBlocking {
        val sessionId = "s-compaction"
        repository.ensureLane(sessionId, "main")
        for (index in 0 until 10) {
            repository.appendToLane(
                sessionId, "main",
                top.wkbin.tianxuan.core.database.HarnessEntryEntity(
                    id = "m-$index",
                    sessionId = sessionId,
                    parentId = repository.findLane(sessionId, "main")!!.leafId,
                    createdAt = index.toLong(),
                    entryType = "message",
                    customType = if (index % 2 == 0) "user" else "assistant",
                    payloadJson = Json.encodeToString(
                        top.wkbin.tianxuan.harness.HarnessMessage.serializer(),
                        message(index),
                    ),
                ),
            )
        }

        val context = compaction.project(sessionId)
        assertEquals(10, context.messages.size)
        assertEquals(null, context.summary)

        // 压缩：保留最近 4 条
        val compacted = compaction.compact(sessionId, context, keepFromIndex = 6)

        assertTrue("压缩后应生成摘要", !compacted.summary.isNullOrBlank())
        assertEquals(4, compacted.messages.size)
        assertEquals("m-6", compacted.messages.first().id)
        assertEquals("m-9", compacted.messages.last().id)

        // 重新投影：摘要 + 保留尾部（旧消息不在投影中）
        val projected = compaction.project(sessionId)
        assertEquals(compacted.summary, projected.summary)
        assertEquals(4, projected.messages.size)

        // 旧消息仍在 entry tree 中（审计与分支恢复能力保留）
        val allEntries = repository.listEntries(sessionId)
        assertEquals("压缩不删除历史 entry", 11, allEntries.size) // 10 条消息 + 1 条 compaction entry
        val compactionEntry = allEntries.firstOrNull { it.entryType == "compaction" }
        assertNotNull(compactionEntry)
    }

    @Test
    fun `compaction is incremental across multiple rounds`() = runBlocking {
        val sessionId = "s-multi"
        repository.ensureLane(sessionId, "main")
        for (index in 0 until 8) {
            repository.appendToLane(
                sessionId, "main",
                top.wkbin.tianxuan.core.database.HarnessEntryEntity(
                    id = "m-$index",
                    sessionId = sessionId,
                    parentId = repository.findLane(sessionId, "main")!!.leafId,
                    createdAt = index.toLong(),
                    entryType = "message",
                    customType = "user",
                    payloadJson = Json.encodeToString(
                        top.wkbin.tianxuan.harness.HarnessMessage.serializer(),
                        message(index),
                    ),
                ),
            )
        }

        val first = compaction.compact(sessionId, compaction.project(sessionId), keepFromIndex = 5)
        val secondContext = compaction.project(sessionId)
        // 再追加 2 条新消息后二次压缩
        for (index in 8 until 10) {
            repository.appendToLane(
                sessionId, "main",
                top.wkbin.tianxuan.core.database.HarnessEntryEntity(
                    id = "m-$index",
                    sessionId = sessionId,
                    parentId = repository.findLane(sessionId, "main")!!.leafId,
                    createdAt = index.toLong(),
                    entryType = "message",
                    customType = "assistant",
                    payloadJson = Json.encodeToString(
                        top.wkbin.tianxuan.harness.HarnessMessage.serializer(),
                        message(index),
                    ),
                ),
            )
        }
        val second = compaction.compact(sessionId, compaction.project(sessionId), keepFromIndex = 3)

        assertTrue("二次压缩应累积摘要", second.summary!!.length >= first.summary!!.length)
        // project 投影 = 一次压缩保留 3 条 + 新追加 2 条 = 5 条；keepFromIndex=3 折叠前 3 条
        assertEquals(2, second.messages.size)
        assertEquals("m-8", second.messages.first().id)
        assertEquals("m-9", second.messages.last().id)
    }

    private suspend fun appendMessageEntry(sessionId: String, id: String, text: String, createdAt: Long) {
        repository.appendToLane(
            sessionId, "main",
            top.wkbin.tianxuan.core.database.HarnessEntryEntity(
                id = id,
                sessionId = sessionId,
                parentId = repository.findLane(sessionId, "main")!!.leafId,
                createdAt = createdAt,
                entryType = "message",
                customType = "user",
                payloadJson = Json.encodeToString(
                    top.wkbin.tianxuan.harness.HarnessMessage.serializer(),
                    UserMessage(id = id, createdAt = createdAt, text = text),
                ),
            ),
        )
    }

    @Test
    fun `messages appended after the caller snapshot are retained, not lost`() = runBlocking {
        val sessionId = "s-stale"
        repository.ensureLane(sessionId, "main")
        repeat(10) { index -> appendMessageEntry(sessionId, "m-$index", "消息 $index", index.toLong()) }
        val context = compaction.project(sessionId)

        // 模拟摘要生成期间（压缩临界区之外）新消息落库：调用方快照已过期。
        // 旧实现直接折叠过期快照，迟到的两条因 sequence 小于压缩 entry 被投影永久丢弃。
        appendMessageEntry(sessionId, "m-10", "迟到消息 A", 100L)
        appendMessageEntry(sessionId, "m-11", "迟到消息 B", 101L)

        val compacted = compaction.compact(sessionId, context, keepFromIndex = 6)
        assertEquals(
            "保留窗口必须来自锁内重读快照，覆盖迟到的两条",
            listOf("m-6", "m-7", "m-8", "m-9", "m-10", "m-11"),
            compacted.messages.map { it.id },
        )
        val projected = compaction.project(sessionId)
        assertEquals(
            listOf("m-6", "m-7", "m-8", "m-9", "m-10", "m-11"),
            projected.messages.map { it.id },
        )
    }

    @Test
    fun `messages landing between the re-read and the compaction write are healed on projection`() = runBlocking {
        val sessionId = "s-heal"
        repository.ensureLane(sessionId, "main")
        repeat(10) { index -> appendMessageEntry(sessionId, "m-$index", "消息 $index", index.toLong()) }
        val context = compaction.project(sessionId)

        // 模拟 acceptRun 直写（不经 laneLock）：发生在锁内重读之后、压缩 entry 落库之前。
        // 这些消息不在 retainedMessagesJson 里，只能靠 sourceWatermarkSequence 水位线在投影时补回。
        compaction.beforeCompactionWriteForTest = {
            appendMessageEntry(sessionId, "m-late-1", "重读后落库的消息 A", 200L)
            appendMessageEntry(sessionId, "m-late-2", "重读后落库的消息 B", 201L)
            // 分支摘要落在同一窗口同样会被 afterSequence 过滤排除，须一并自愈补回
            repository.appendToLane(
                sessionId, "main",
                top.wkbin.tianxuan.core.database.HarnessEntryEntity(
                    id = "bs-late",
                    sessionId = sessionId,
                    parentId = repository.findLane(sessionId, "main")!!.leafId,
                    createdAt = 202L,
                    entryType = CompactionManager.BRANCH_SUMMARY_ENTRY_TYPE,
                    customType = null,
                    payloadJson = Json.encodeToString(
                        BranchSummaryPayload.serializer(),
                        BranchSummaryPayload(
                            summary = "被放弃分支的关键结论",
                            fromLeafId = null,
                            summarizedMessageCount = 3,
                            createdAt = 202L,
                        ),
                    ),
                ),
            )
        }
        try {
            compaction.compact(sessionId, context, keepFromIndex = 6)
        } finally {
            compaction.beforeCompactionWriteForTest = null
        }

        val projected = compaction.project(sessionId)
        assertEquals(
            "水位线自愈必须补回重读与落库之间被直写的消息",
            listOf("m-6", "m-7", "m-8", "m-9", "m-late-1", "m-late-2"),
            projected.messages.map { it.id },
        )
        assertTrue(
            "窗口内的分支摘要须一并自愈注入",
            projected.branchSummaries.contains("被放弃分支的关键结论"),
        )
    }

    @Test
    fun `queued prompts survive runtime recreation in order`() = runBlocking {
        val sessionId = "s-queue"
        queues.enqueue(sessionId, PromptQueue.NEXT_RUN, PendingMessage("第一条", createdAt = 1L))
        queues.enqueue(sessionId, PromptQueue.NEXT_RUN, PendingMessage("第二条", createdAt = 2L))
        queues.enqueue(sessionId, PromptQueue.STEER, PendingMessage("插队", createdAt = 3L))

        // 模拟进程重启：仅从数据库重建队列管理器
        val revived = PromptQueueManager(repository, Json, store)

        val nextRun = revived.list(sessionId, PromptQueue.NEXT_RUN)
        assertEquals(listOf("第一条", "第二条"), nextRun.map { it.second.text })
        assertEquals(listOf("插队"), revived.list(sessionId, PromptQueue.STEER).map { it.second.text })

        // 消费顺序与入队一致，且原子转成 entry
        val consumed = revived.consume(sessionId, PromptQueue.NEXT_RUN)
        assertEquals(listOf("第一条", "第二条"), consumed.map { it.text })
        assertTrue(revived.list(sessionId, PromptQueue.NEXT_RUN).isEmpty())
        assertEquals(2, repository.listEntries(sessionId).size)
        assertEquals("第二条", repository.findLane(sessionId, "main")!!.leafId?.let { leafId ->
            repository.listEntries(sessionId).first { it.id == leafId }
                .let { entry -> Json.decodeFromString(top.wkbin.tianxuan.harness.HarnessMessage.serializer(), entry.payloadJson) }
                .let { (it as UserMessage).text }
        })
    }

    @Test
    fun `an omitted dynamic timestamp never changes the identity of a reloaded queue item`() = runBlocking {
        val session = "queue-time"
        repository.enqueue(
            HarnessQueueItemEntity("q", session, "main", null, "next_run", 123L, """{"text":"first"}"""),
        )
        val expected = PendingMessage("first", createdAt = 123L)
        assertEquals(expected, queues.listAll(session).single().message)
        assertEquals(expected, queues.editById(session, "q", toSteer = false)?.message)
    }

    @Test
    fun `queue edits target the exact owner and ID even after an earlier prompt disappeared`() = runBlocking {
        val id = "owner"
        val first = queues.enqueue(id, PromptQueue.NEXT_RUN, PendingMessage("first", createdAt = 1L))
        val second = queues.enqueue(id, PromptQueue.NEXT_RUN, PendingMessage("second", createdAt = 2L))
        val third = queues.enqueue(id, PromptQueue.NEXT_RUN, PendingMessage("third", createdAt = 3L))
        assertNull(queues.editById("other", second, toSteer = false))
        assertNull(queues.editById(id, second, toSteer = false, laneName = "other"))
        assertNull(queues.editById(id, second, toSteer = true)) // No active turn for steering.
        assertEquals("first", queues.editById(id, first, toSteer = false)?.message?.text)
        val claims = (0..3).map {
            async(Dispatchers.IO) { queues.editById(id, second, toSteer = false) }
        }.awaitAll()
        assertEquals("second", claims.filterNotNull().single().message.text)
        assertEquals(third, queues.listAll(id).single().id)
    }

    @Test
    fun `promotion to steer preserves attachments retires queued task and cannot be applied twice`() = runBlocking {
        val session = "promote"
        val operations = OperationCoordinator(repository, Json, HarnessEventBus())
        val op = operations.beginRun(session)
        val task = AgentTaskEntity(
            id = "queued", sessionId = session, title = "next", description = "next",
            status = AgentTaskStatus.QUEUED, createdAt = 1L, updatedAt = 1L,
        )
        database.agentTaskDao().upsertTask(task)
        val message = PendingMessage("next", listOf("image"), createdAt = 2L, taskId = task.id)
        val id = queues.enqueue(session, PromptQueue.NEXT_RUN, message)
        val old = repository.listAllQueues(session, "main").single()
        assertNull(old.operationId)
        assertEquals(message, queues.editById(session, id, toSteer = true)?.message)
        assertNull(queues.editById(session, id, toSteer = true))
        assertTrue(!repository.editQueuedPrompt(old, replacement = null, taskId = task.id))
        assertEquals(AgentTaskStatus.CANCELLED, database.agentTaskDao().getTaskById(task.id)?.status)
        val moved = queues.listAll(session).single()
        assertEquals(PromptQueue.STEER, moved.queue)
        assertEquals(message.copy(taskId = null), moved.message)
        assertEquals(op, repository.listAllQueues(session, "main").single().operationId)
        assertEquals("next", queues.consume(session, PromptQueue.STEER).single().text)
        assertTrue(queues.listAll(session).isEmpty())
    }

    @Test
    fun `concurrent enqueues keep deterministic order`() = runBlocking {
        val sessionId = "s-race"
        (1..20).map { index ->
            async(Dispatchers.IO) {
                queues.enqueue(sessionId, PromptQueue.NEXT_RUN, PendingMessage("消息-$index", createdAt = index.toLong()))
            }
        }.awaitAll()

        val items = queues.list(sessionId, PromptQueue.NEXT_RUN)
        assertEquals(20, items.size)
        // createdAt 单调（created_at, id 排序），无丢失
        val timestamps = items.map { it.second.createdAt }
        assertEquals(timestamps.sorted(), timestamps)

        // 单条取消不影响其余
        queues.cancel(sessionId, PromptQueue.NEXT_RUN, index = 5)
        assertEquals(19, queues.list(sessionId, PromptQueue.NEXT_RUN).size)
    }

    @Test
    fun `queues are isolated per lane`() = runBlocking {
        val sessionId = "s-lanes"
        queues.enqueue(sessionId, PromptQueue.NEXT_RUN, PendingMessage("主 lane 消息", createdAt = 1L))
        queues.enqueue(sessionId, PromptQueue.NEXT_RUN, PendingMessage("子 lane 消息", createdAt = 2L), laneName = "subagent:test:1")

        assertEquals(listOf("主 lane 消息"), queues.list(sessionId, PromptQueue.NEXT_RUN).map { it.second.text })
        assertEquals(listOf("子 lane 消息"), queues.list(sessionId, PromptQueue.NEXT_RUN, laneName = "subagent:test:1").map { it.second.text })

        // 消费子 lane 队列只影响该 lane 的 entry tree
        val consumed = queues.consume(sessionId, PromptQueue.NEXT_RUN, laneName = "subagent:test:1")
        assertEquals(listOf("子 lane 消息"), consumed.map { it.text })
        assertEquals("子 lane 消息", repository.findLane(sessionId, "subagent:test:1")!!.leafId?.let { leafId ->
            repository.listEntries(sessionId).first { it.id == leafId }
                .let { entry -> Json.decodeFromString(top.wkbin.tianxuan.harness.HarnessMessage.serializer(), entry.payloadJson) }
                .let { (it as UserMessage).text }
        })
        // 主 lane 队列不受影响
        assertEquals(1, queues.list(sessionId, PromptQueue.NEXT_RUN).size)
        assertNull(repository.findLane(sessionId, "main")!!.leafId)
    }
}
