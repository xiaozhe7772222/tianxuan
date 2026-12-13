package top.wkbin.tianxuan.harness.recovery

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AgentApprovalRepository
import top.wkbin.tianxuan.core.database.AgentApprovalRequestEntity
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.HarnessRuntimeDao
import top.wkbin.tianxuan.core.database.HarnessRuntimeRepository
import top.wkbin.tianxuan.core.database.HarnessLaneResultEntity
import top.wkbin.tianxuan.core.common.logging.AppLogger
import top.wkbin.tianxuan.core.common.logging.SensitiveDataRedactor
import top.wkbin.tianxuan.core.database.RoomHarnessRuntimeRepository
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.events.HarnessEventBus
import top.wkbin.tianxuan.harness.operation.OperationCoordinator
import top.wkbin.tianxuan.harness.operation.OperationPhase
import top.wkbin.tianxuan.harness.operation.OperationStatus
import top.wkbin.tianxuan.harness.operation.ReplayPolicy
import top.wkbin.tianxuan.harness.session.SessionTreeStore

/**
 * 崩溃恢复集成测试：真实 Room 持久化 + OperationCoordinator + RecoveryManager 全链路。
 * 模拟"进程死亡"的方式是丢弃内存中的对象、仅从数据库重建 coordinator——
 * 与真机进程重启后 loadSession → recoverSession 的路径一致。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class HarnessRecoveryIntegrationTest {

    private lateinit var database: AppDatabase
    private lateinit var repository: HarnessRuntimeRepository
    private lateinit var eventBus: HarnessEventBus
    private lateinit var store: SessionTreeStore
    private lateinit var coordinator: OperationCoordinator
    private lateinit var recoveryManager: RecoveryManager
    private lateinit var approvals: AgentApprovalRepository

    @Before
    fun setUp() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        database = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java)
            .allowMainThreadQueries()
            .build()
        repository = RoomHarnessRuntimeRepository(database.harnessRuntimeDao())
        eventBus = HarnessEventBus()
        store = SessionTreeStore(repository, Json, AppLogger(context, SensitiveDataRedactor { it }))
        rebuildRuntime()
    }

    @After
    fun tearDown() {
        database.close()
    }

    /** 模拟进程重启：一切内存对象丢弃，仅数据库保留。 */
    private fun rebuildRuntime() {
        coordinator = OperationCoordinator(repository, Json, eventBus)
        approvals = AgentApprovalRepository(database.agentApprovalDao())
        recoveryManager = RecoveryManager(repository, coordinator, approvals, Json, store, eventBus)
    }

    private fun user(text: String) = UserMessage(id = "u-$text", createdAt = 1L, text = text)

    private fun request(session: String, operation: String?, call: String, id: String = "req-$call") =
        AgentApprovalRequestEntity(
            id = id, sessionId = session, operationId = operation, toolCallId = call, toolName = "ask_user",
            argumentsJson = "{}", workspace = "", riskLevel = "none", reason = "提问", summary = "确认",
            createdAt = 1L, expiresAt = Long.MAX_VALUE,
        )

    @Test
    fun `restart preserves a pending question and late read without replaying or claiming`() = runBlocking {
        val session = "s-pending"
        val id = coordinator.acceptRun(session, user("hi"))
        val ask = ToolCall("ask", 2L, HarnessTool.ASK_USER, kotlinx.serialization.json.buildJsonObject {})
        val read = ToolCall("read", 3L, HarnessTool.READ, kotlinx.serialization.json.buildJsonObject {})
        coordinator.toolIntent(id, ask, "{}", ReplayPolicy.NEVER, 1)
        coordinator.toolIntent(id, read, "{}", ReplayPolicy.SAFE, 1)
        val pending = request(session, id, ask.id)
        approvals.create(pending)
        coordinator.toolSettled(id, ToolResult("question", 4L, ask.id, true, "等待", awaitingApproval = true, approvalRequestId = pending.id), 1)
        coordinator.toolSettled(id, ToolResult("late", 5L, read.id, true, "完成"), 1)
        repeat(2) {
            rebuildRuntime()
            assertEquals(RecoveryOutcome.WaitingApproval, recoveryManager.recoverSession(session))
            assertEquals(OperationStatus.WAITING_APPROVAL.id, repository.findOperation(id)?.status)
            assertEquals(ask.id, repository.findOperation(id)?.pendingEffectId)
            assertEquals(pending, approvals.find(pending.id))
            assertEquals(5, repository.listEntries(session).size)
        }
    }

    @Test
    fun `request persisted before result commit and older overwritten wait snapshots both recover`() = runBlocking {
        for (settled in listOf(false, true)) {
            val session = "s-window-$settled"
            val id = coordinator.acceptRun(session, user(session))
            val call = ToolCall("ask-$settled", 2L, HarnessTool.ASK_USER, kotlinx.serialization.json.buildJsonObject {})
            coordinator.toolIntent(id, call, "{}", ReplayPolicy.NEVER, 1)
            val pending = request(session, id, call.id)
            approvals.create(pending)
            if (settled) {
                // 模拟旧版本落下的 RUNNING / TOOL_SETTLED 快照，已丢失 pendingEffectId。
                coordinator.toolSettled(id, ToolResult("old-result", 3L, call.id, true, "等待", awaitingApproval = true), 1)
                val waiting = repository.findOperation(id)!!
                database.harnessRuntimeDao().upsertOperation(
                    waiting.copy(
                        status = OperationStatus.RUNNING.id,
                        phase = OperationPhase.TOOL_SETTLED.id,
                        stateJson = """{"phase":"tool_settled"}""",
                        pendingEffectId = null,
                    ),
                )
            }
            rebuildRuntime()
            assertEquals(RecoveryOutcome.WaitingApproval, recoveryManager.recoverSession(session))
            assertEquals(OperationStatus.WAITING_APPROVAL.id, repository.findOperation(id)?.status)
            assertEquals(call.id, repository.findOperation(id)?.pendingEffectId)
            assertEquals(if (settled) 3 else 2, repository.listEntries(session).size)
            assertEquals(pending, approvals.find(pending.id))
        }
    }

    @Test
    fun `expired wait receives exactly one terminal result even with unrelated pending rows`() = runBlocking {
        val session = "expired-real"
        val id = coordinator.acceptRun(session, user("request"))
        val call = ToolCall("ask", 2L, HarnessTool.ASK_USER, kotlinx.serialization.json.buildJsonObject {})
        coordinator.toolIntent(id, call, "{}", ReplayPolicy.NEVER, 1)
        val expired = request(session, id, call.id).copy(expiresAt = 2L)
        approvals.create(expired)
        approvals.create(request(session, id, "other-call"))
        approvals.create(request(session, id, call.id, "wrong-request"))
        coordinator.toolSettled(id, ToolResult("prompt", 3L, call.id, true, "等待", awaitingApproval = true, approvalRequestId = expired.id), 1)
        rebuildRuntime()
        val outcome = recoveryManager.recoverSession(session) as RecoveryOutcome.Suspended
        assertTrue(outcome.historyChanged && outcome.requiresReview)
        rebuildRuntime()
        assertEquals(RecoveryOutcome.Clean, recoveryManager.recoverSession(session))
        val reply = store.load(session).filterIsInstance<ToolResult>().single { !it.awaitingApproval }
        assertEquals(call.id, reply.toolCallId)
        assertTrue(!reply.success)
        assertEquals("APPROVAL_UNAVAILABLE", reply.metadata["errorCode"])
        assertNull(coordinator.active(session))
    }

    @Test
    fun `a committed answer never revives a stale pending row`() = runBlocking {
        val session = "answered"
        val id = coordinator.acceptRun(session, user("question"))
        val call = ToolCall("ask", 2L, HarnessTool.ASK_USER, kotlinx.serialization.json.buildJsonObject {})
        coordinator.toolIntent(id, call, "{}", ReplayPolicy.NEVER, 1)
        approvals.create(request(session, id, call.id))
        coordinator.toolSettled(id, ToolResult("prompt", 3L, call.id, true, "等待", awaitingApproval = true), 1)
        coordinator.toolSettled(id, ToolResult("answer", 4L, call.id, true, "yes"), 1)
        rebuildRuntime()
        assertTrue(recoveryManager.recoverSession(session) is RecoveryOutcome.Suspended)
        assertEquals("yes", store.load(session).filterIsInstance<ToolResult>().single { !it.awaitingApproval }.output)
    }

    @Test
    fun `approved effect interrupted before result never replays or duplicates the original call`() = runBlocking {
        val session = "approved"
        val id = coordinator.acceptRun(session, user("request"))
        val call = ToolCall("write", 2L, HarnessTool.WRITE, kotlinx.serialization.json.buildJsonObject {})
        coordinator.toolIntent(id, call, "{}", ReplayPolicy.NEVER, 1)
        val pending = request(session, id, call.id).copy(toolName = "write")
        approvals.create(pending)
        coordinator.toolSettled(id, ToolResult("prompt", 3L, call.id, true, "等待", awaitingApproval = true, approvalRequestId = pending.id), 1)
        assertTrue(approvals.claimPending(pending.id, AgentApprovalRequestEntity.STATUS_APPROVED))
        coordinator.recordApprovedExecution(id, call.id, pending.id)
        rebuildRuntime()
        assertEquals(RecoveryOutcome.ToolInterrupted(id, call.id), recoveryManager.recoverSession(session))
        rebuildRuntime()
        assertTrue((recoveryManager.recoverSession(session) as RecoveryOutcome.Suspended).requiresReview)
        val history = store.load(session)
        assertEquals(1, history.filterIsInstance<ToolCall>().size)
        val result = history.filterIsInstance<ToolResult>().single { !it.awaitingApproval }
        assertEquals("TOOL_OUTCOME_UNKNOWN", result.metadata["errorCode"])
        assertTrue(result.output.contains("核验"))
    }

    @Test
    fun `unknown or inconsistent replay flags do not authorize a replay`() = runBlocking {
        for ((i, policy) in listOf(null, "future", "safe").withIndex()) {
            val session = "unsafe-$i"
            val id = coordinator.acceptRun(session, user(session))
            val call = ToolCall("write-$i", 2L, HarnessTool.WRITE, kotlinx.serialization.json.buildJsonObject {})
            coordinator.toolIntent(id, call, "{}", ReplayPolicy.NEVER, 1)
            database.harnessRuntimeDao().upsertOperation(repository.findOperation(id)!!.copy(replayPolicy = policy))
            rebuildRuntime()
            assertEquals(RecoveryOutcome.ToolInterrupted(id, call.id), recoveryManager.recoverSession(session))
            assertEquals(OperationStatus.SUSPENDED.id, coordinator.active(session)?.status)
            assertEquals(1, store.load(session).filterIsInstance<ToolResult>().size)
        }
    }

    @Test
    fun `expired request is not kept alive by another operation or unrelated legacy request`() = runBlocking {
        val session = "s-expired"
        val id = coordinator.acceptRun(session, user("hi"))
        coordinator.waitingApproval(id, "call")
        val expired = request(session, id, "call").copy(expiresAt = 2L)
        val other = request(session, "different", "call", "other")
        val legacy = request(session, null, "unrelated")
        listOf(expired, other, legacy).forEach { approvals.create(it) }
        rebuildRuntime()
        assertTrue(recoveryManager.recoverSession(session) is RecoveryOutcome.Suspended)
        assertNull(repository.findLane(session, "main")?.currentOperationId)
        listOf(expired, other, legacy).forEach { assertEquals(it, approvals.find(it.id)) }
    }

    @Test
    fun `legacy unbound request requires exact call identity and remains unclaimed`() = runBlocking {
        val session = "s-legacy"
        val id = coordinator.acceptRun(session, user("hi"))
        coordinator.waitingApproval(id, "call")
        val legacy = request(session, null, "call")
        approvals.create(legacy)
        rebuildRuntime()
        assertEquals(RecoveryOutcome.WaitingApproval, recoveryManager.recoverSession(session))
        assertEquals(legacy, approvals.find(legacy.id))
    }

    @Test
    fun `clean session has nothing to recover`() = runBlocking {
        val outcome = recoveryManager.recoverSession("clean-session")
        assertTrue(outcome is RecoveryOutcome.Clean)
    }

    @Test
    fun `provider intent crash suspends operation and is reclaimed by next run`() = runBlocking {
        val sessionId = "s-provider"
        val operationId = coordinator.acceptRun(sessionId, user("hi"))
        // 崩溃：模型请求已发出（intent 落盘）但结果未写入
        coordinator.providerIntent(operationId, "assistant-1", round = 0, attempt = 1, maxAttempts = 1)

        rebuildRuntime()

        val outcome = recoveryManager.recoverSession(sessionId)
        assertTrue("模型请求中断应进入 Suspended", outcome is RecoveryOutcome.Suspended)

        // 恢复后：状态挂起，但 lane 仍被占用
        val suspended = repository.findOperation(operationId)!!
        assertEquals(OperationStatus.SUSPENDED.id, suspended.status)

        // 用户直接发新消息：接管旧操作，正常运行
        rebuildRuntime()
        val freshOperationId = coordinator.acceptRun(sessionId, user("again"))
        assertTrue(freshOperationId != operationId)
        assertEquals(freshOperationId, repository.findLane(sessionId, "main")!!.currentOperationId)
        // 旧操作被 finish，历史 entry 全部保留
        assertEquals("aborted", database.harnessRuntimeDao().let { dao ->
            dao.listActiveOperations(sessionId).none { it.id == operationId }.let { if (it) "aborted" else "still-active" }
        })
        assertTrue(repository.listEntries(sessionId).size >= 2)
    }

    @Test
    fun `never replay tool gets interrupted result instead of re-execution`() = runBlocking {
        val sessionId = "s-tool"
        val operationId = coordinator.acceptRun(sessionId, user("rm something"))
        val toolCall = ToolCall(
            id = "call-1",
            createdAt = 2L,
            tool = top.wkbin.tianxuan.harness.HarnessTool.BASE,
            args = kotlinx.serialization.json.buildJsonObject {
                put("command", kotlinx.serialization.json.JsonPrimitive("rm -rf /tmp/x"))
            },
            rawToolName = "base",
        )
        // 崩溃：工具 intent 已落盘（NEVER 策略），执行结果未写入
        coordinator.toolIntent(operationId, toolCall, """{"command":"rm -rf /tmp/x"}""", ReplayPolicy.NEVER, round = 0)

        rebuildRuntime()

        val outcome = recoveryManager.recoverSession(sessionId)
        assertTrue("不可重放工具应返回 ToolInterrupted", outcome is RecoveryOutcome.ToolInterrupted)
        assertEquals("call-1", (outcome as RecoveryOutcome.ToolInterrupted).toolCallId)

        // 中断结果作为 ToolResult entry 写入树中（不重放执行）
        val entries = repository.listEntries(sessionId)
        val toolResult = entries.mapNotNull { entry ->
            runCatching { Json.decodeFromString(top.wkbin.tianxuan.harness.HarnessMessage.serializer(), entry.payloadJson) }
                .getOrNull() as? ToolResult
        }.singleOrNull()
        assertTrue("应写入一条中断 ToolResult", toolResult != null)
        assertEquals("call-1", toolResult!!.toolCallId)
        assertTrue(!toolResult.success)
        assertTrue(toolResult.output.contains("未再次执行"))
    }

    @Test
    fun `safe replay tool interrupts with distinct reason`() = runBlocking {
        val sessionId = "s-safe"
        val operationId = coordinator.acceptRun(sessionId, user("read file"))
        val toolCall = ToolCall(
            id = "call-2",
            createdAt = 2L,
            tool = top.wkbin.tianxuan.harness.HarnessTool.READ,
            args = kotlinx.serialization.json.buildJsonObject {
                put("path", kotlinx.serialization.json.JsonPrimitive("a.txt"))
            },
        )
        coordinator.toolIntent(operationId, toolCall, """{"path":"a.txt"}""", ReplayPolicy.SAFE, round = 0)

        rebuildRuntime()

        val outcome = recoveryManager.recoverSession(sessionId)
        assertTrue(outcome is RecoveryOutcome.Suspended)
        assertTrue((outcome as RecoveryOutcome.Suspended).reason.contains("可安全重放"))
    }

    @Test
    fun `corrupted operation state suspends without crashing recovery`() = runBlocking {
        val sessionId = "s-corrupt"
        val operationId = coordinator.acceptRun(sessionId, user("hi"))
        // 直接破坏持久化状态（模拟半截写入）
        val dao = database.harnessRuntimeDao()
        val corrupted = repository.findOperation(operationId)!!.copy(stateJson = "{not-valid-json")
        dao.upsertOperation(corrupted)

        rebuildRuntime()

        val outcome = recoveryManager.recoverSession(sessionId)
        assertTrue("损坏状态应进入 Suspended 而非抛异常", outcome is RecoveryOutcome.Suspended)
        assertTrue((outcome as RecoveryOutcome.Suspended).reason.contains("运行状态损坏"))
    }

    @Test
    fun `recovery suspends main and subagent lanes`() = runBlocking {
        val sessionId = "s-multi-lane"
        val mainId = coordinator.acceptRun(sessionId, user("main"))
        val subId = coordinator.beginRun(sessionId, "subagent-one")
        coordinator.providerIntent(mainId, "main-answer", 0, 1, 1)
        coordinator.providerIntent(subId, "sub-answer", 0, 1, 1)
        rebuildRuntime()

        assertTrue(recoveryManager.recoverSession(sessionId) is RecoveryOutcome.Suspended)
        assertEquals(OperationStatus.SUSPENDED.id, repository.findOperation(mainId)?.status)
        assertEquals(OperationStatus.SUSPENDED.id, repository.findOperation(subId)?.status)
    }

    @Test
    fun `finishing an old operation preserves a newer lane owner`() = runBlocking {
        val sessionId = "s-lane-cas"
        val oldId = coordinator.acceptRun(sessionId, user("old"))
        val dao = database.harnessRuntimeDao()
        val oldLane = repository.findLane(sessionId, "main")!!
        dao.upsertLane(oldLane.copy(currentOperationId = "new-owner"))

        dao.finishOperation(
            HarnessLaneResultEntity(sessionId, "main", oldId, "aborted", null, null, 9L),
            oldLane.copy(currentOperationId = null, updatedAt = 9L),
        )

        assertEquals("new-owner", repository.findLane(sessionId, "main")?.currentOperationId)
    }

    @Test
    fun `recovery events are observable on the bus`() = runBlocking {
        val sessionId = "s-events"
        val operationId = coordinator.acceptRun(sessionId, user("hi"))
        coordinator.providerIntent(operationId, "a-1", 0, 1, 1)

        val events = mutableListOf<top.wkbin.tianxuan.harness.events.HarnessEvent>()
        val job = GlobalScope.launch(Dispatchers.Unconfined) {
            eventBus.events.collect { events += it }
        }
        try {
            rebuildRuntime()
            recoveryManager.recoverSession(sessionId)
            assertTrue(events.any { it is top.wkbin.tianxuan.harness.events.HarnessEvent.RecoveryApplied })
        } finally {
            job.cancel()
        }
    }
}
