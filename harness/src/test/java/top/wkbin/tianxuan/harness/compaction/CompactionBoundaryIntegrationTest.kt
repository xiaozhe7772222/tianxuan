package top.wkbin.tianxuan.harness.compaction

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import java.lang.reflect.Proxy
import java.util.UUID
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.common.logging.AppLogger
import top.wkbin.tianxuan.core.common.logging.SensitiveDataRedactor
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.RoomHarnessRuntimeRepository
import top.wkbin.tianxuan.core.network.FileDownloader
import top.wkbin.tianxuan.core.security.SecretRedactor
import top.wkbin.tianxuan.harness.ApprovalPolicyEngine
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.HarnessPathResolver
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolCallMode
import top.wkbin.tianxuan.harness.ToolExecutor
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.WorkspaceFileAccess
import top.wkbin.tianxuan.harness.effects.ToolRecoveryNotice
import top.wkbin.tianxuan.harness.session.ApiMessageProjector
import top.wkbin.tianxuan.harness.session.SessionTreeStore
import top.wkbin.tianxuan.runtime.LinuxRuntime

/** No model, network, process or tool replay; use the real session tree and compression tool. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CompactionBoundaryIntegrationTest {
    @get:Rule val folder = TemporaryFolder()
    private val session = "boundaries"
    private val anchor = "保留这段对话作为当前轮次"
    private val user = UserMessage("first", 1, "记住本地测试结果")
    private val later = UserMessage("last", 8, anchor)
    private fun call(id: String) = ToolCall(id, 2, HarnessTool.READ, buildJsonObject { put("path", "note.txt") })
    private fun result(id: String) = ToolResult("result-$id", 3, id, true, "本地结果")
    private val dbName = "compaction-test-" + UUID.randomUUID()
    private lateinit var db: AppDatabase
    private lateinit var store: SessionTreeStore
    private lateinit var manager: CompactionManager

    @Before fun open() = reopenStore()

    private fun reopenStore() {
        if (::db.isInitialized) db.close()
        val context = ApplicationProvider.getApplicationContext<Context>()
        db = Room.databaseBuilder(context, AppDatabase::class.java, dbName).allowMainThreadQueries().build()
        val repo = RoomHarnessRuntimeRepository(db.harnessRuntimeDao())
        store = SessionTreeStore(repo, Json, AppLogger(context, SensitiveDataRedactor { it }))
        manager = CompactionManager(repo, Json, store)
    }

    @After fun close() {
        if (::db.isInitialized) db.close()
        ApplicationProvider.getApplicationContext<Context>().deleteDatabase(dbName)
    }

    private suspend fun append(vararg messages: HarnessMessage) {
        messages.forEach { store.append(session, it) }
    }

    @Test fun cutInsidePairKeepsBothSidesInNativeAndTextRequestsAfterRestore() = runBlocking {
        append(user, call("a"), result("a"), later)
        manager.compact(session, manager.project(session), keepFromIndex = 2)
        reopenStore()

        val tail = manager.project(session).messages
        assertEquals(listOf(call("a"), result("a"), later), tail)
        assertEquals(1, manager.latestSnapshot(session)?.foldedMessageCount)
        assertEquals(user, store.read(session, user.id))
        val native = ApiMessageProjector.project(tail, ToolCallMode.NATIVE, visionEnabled = false)
        assertEquals(listOf("assistant", "tool", "user"), native.map { it.role })
        assertEquals("a", native.first().tool_calls?.single()?.id)
        assertEquals("a", native[1].tool_call_id)
        val asText = ApiMessageProjector.project(tail, ToolCallMode.JSON_TEXT, visionEnabled = false)
        assertEquals(listOf("assistant", "user", "user"), asText.map { it.role })
        assertTrue(asText[1].content.orEmpty().contains("本地结果"))
    }

    @Test fun outOfOrderResultCannotCloseItsUnansweredSiblingAcrossReload() = runBlocking {
        val pending = call("unanswered")
        val answered = call("answered")
        append(user, pending, answered, result("answered"), later)
        manager.compact(session, manager.project(session), keepFromIndex = 4)
        reopenStore()

        val retained = manager.project(session).messages
        assertEquals(listOf(pending, answered, result("answered"), later), retained)
        assertEquals(listOf(pending), store.readWithRelated(session, pending.id))
        val native = ApiMessageProjector.project(retained, ToolCallMode.NATIVE, visionEnabled = false)
        assertEquals(listOf("answered"), native.flatMap { it.tool_calls.orEmpty() }.map { it.id })
        assertEquals(listOf("answered"), native.mapNotNull { it.tool_call_id })
        assertEquals(1, manager.latestSnapshot(session)?.foldedMessageCount)
    }

    @Test fun waitingForApprovalIsNotAFinalResult() = runBlocking {
        val wait = result("a").copy(id = "waiting", success = false, awaitingApproval = true)
        val messages = listOf(user, call("a"), wait, result("a"), later)
        assertEquals(listOf(true, true, false, false, true, true), ToolPairingBalance.cutBalanced(messages).toList())
        assertEquals(1, ToolPairingBalance.findBalancedCut(messages, 3))
        assertEquals(4, ToolPairingBalance.findBalancedCut(messages, 4))
    }

    @Test fun noSafePrefixMustNotCrossTheRequestedAnchor() = runBlocking {
        append(call("a"), result("a"), later)
        val previous = manager.project(session)
        val now = manager.compact(session, previous, keepFromIndex = 1)
        assertEquals(previous, now)
        assertNull(manager.latestSnapshot(session))
        assertEquals(0L, manager.compactionRevision.value)
    }

    @Test fun unknownOutcomeStaysAttachedToItsCallAndIsNotReportedAsSuccess() = runBlocking {
        val recorded = call("local").copy(tool = HarnessTool.WRITE)
        val notice = ToolRecoveryNotice.OUTCOME_UNKNOWN.result("notice", 3, recorded.id)
        append(user, recorded, notice, later)
        manager.compact(session, manager.project(session), keepFromIndex = 2)
        reopenStore()

        assertEquals(listOf(recorded, notice), store.readWithRelated(session, notice.id))
        assertEquals(listOf(recorded, notice, later), manager.project(session).messages)
        val restored = store.read(session, notice.id) as ToolResult
        assertFalse(restored.success)
        assertEquals("TOOL_OUTCOME_UNKNOWN", restored.metadata["errorCode"])
        assertEquals(4, store.load(session).size)
    }

    private inline fun <reified T> unusedPort(): T = Proxy.newProxyInstance(
        T::class.java.classLoader, arrayOf(T::class.java),
    ) { _, method, _ -> error("Unexpected external call: " + method.name) } as T

    private suspend fun requestCompression(): ToolResult {
        val paths = HarnessPathResolver()
        val executor = ToolExecutor(
            WorkspaceFileAccess(folder.root), unusedPort<LinuxRuntime>(), paths,
            ApprovalPolicyEngine(paths), SecretRedactor(), unusedPort<FileDownloader>(), compactionManager = manager,
        )
        val request = ToolCall("compress", 10, HarnessTool.COMPRESS, buildJsonObject {
            put("mode", "before")
            put("anchor", anchor)
        })
        return executor.execute(request, session, "/workspace/test")
    }

    @Test fun explicitRequestDoesNotClaimCompressionWhenFirstCallHasNoResult() = runBlocking {
        append(call("open"), later)
        val result = requestCompression()
        assertFalse(result.output, result.success)
        assertTrue(result.output, result.output.contains("未压缩"))
        assertNull(manager.latestSnapshot(session))
        assertEquals(listOf(call("open"), later), manager.project(session).messages)
    }

    @Test fun explicitRequestReportsActualFoldedCountForParallelCalls() = runBlocking {
        append(user, call("open"), call("done"), result("done"), later)
        val result = requestCompression()
        assertTrue(result.output, result.success)
        assertTrue(result.output, result.output.contains("折叠 1 条"))
        assertEquals(1, manager.latestSnapshot(session)?.foldedMessageCount)
        assertEquals(4, manager.project(session).messages.size)
    }

    @Test fun tailAppendDoesNotReduceTheReportedCommitCount() = runBlocking {
        append(user, call("a"), result("a"), later)
        val beforeAppend = manager.project(session)
        val additional = UserMessage("new", 9, "追加一条消息")
        append(additional)
        val attempt = manager.compactReporting(session, beforeAppend, keepFromIndex = 2)
        assertEquals(1, attempt.foldedCount)
        assertEquals(listOf(call("a"), result("a"), later, additional), attempt.context.messages)
        reopenStore()
        assertEquals(attempt.context.messages, manager.project(session).messages)
        assertEquals(attempt.foldedCount, manager.latestSnapshot(session)?.foldedMessageCount)
    }

    @Test fun aParallelGroupCanBeFoldedOnceEveryCallHasAnOutcome() = runBlocking {
        append(user, call("a"), call("b"), result("b"), result("a"), later)
        val attempt = manager.compactReporting(session, manager.project(session), keepFromIndex = 5)
        assertEquals(5, attempt.foldedCount)
        reopenStore()
        assertEquals(listOf(later), manager.project(session).messages)
        assertEquals(listOf(call("b"), result("b")), store.readWithRelated(session, "b"))
    }
}
