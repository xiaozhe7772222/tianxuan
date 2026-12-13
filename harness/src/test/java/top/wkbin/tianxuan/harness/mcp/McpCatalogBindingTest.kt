package top.wkbin.tianxuan.harness.mcp

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import java.lang.reflect.Proxy
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import top.wkbin.tianxuan.core.common.logging.AppLogger
import top.wkbin.tianxuan.core.common.logging.SensitiveDataRedactor
import top.wkbin.tianxuan.core.database.AgentApprovalRepository
import top.wkbin.tianxuan.core.database.AgentApprovalRequestEntity
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.McpServerRepository
import top.wkbin.tianxuan.core.datastore.AgentPreferences
import top.wkbin.tianxuan.core.datastore.SettingsDataStore
import top.wkbin.tianxuan.core.model.McpConnectionState
import top.wkbin.tianxuan.core.model.McpServerConfig
import top.wkbin.tianxuan.core.model.ApprovalMode
import top.wkbin.tianxuan.core.model.RunMode
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.core.network.FileDownloader
import top.wkbin.tianxuan.core.security.SecretManager
import top.wkbin.tianxuan.core.security.SecretRedactor
import top.wkbin.tianxuan.harness.ApprovalPolicyEngine
import top.wkbin.tianxuan.harness.HarnessPathResolver
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolExecutor
import top.wkbin.tianxuan.harness.WorkspaceFileAccess
import top.wkbin.tianxuan.harness.events.AgentEventLogger
import top.wkbin.tianxuan.runtime.LinuxRuntime

/** Real Room, repository, ToolExecutor and STDIO framing; metadata replies exist only in memory. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], shadows = [McpCatalogBindingTest.FixtureCodec::class],
    instrumentedPackages = ["top.wkbin.tianxuan.core.security"])
class McpCatalogBindingTest {
    /** In-memory fixture values only: Robolectric has no device keystore. */
    @Implements(value = SecretManager::class, isInAndroidSdk = false)
    class FixtureCodec {
        @Implementation fun encrypt(value: String) = value
        @Implementation fun decrypt(value: String) = value
    }

    @get:Rule val directory = TemporaryFolder()
    private val server = McpServerConfig("sample", "Sample", command = "fixture", args = listOf("--repository", "/workspace"))
    private val fixture = MetadataFixture()
    private val runtimeState = MutableStateFlow<RuntimeState>(RuntimeState.Ready)
    private lateinit var approvals: AgentApprovalRepository
    private lateinit var db: AppDatabase
    private lateinit var repository: McpServerRepository
    private lateinit var manager: McpManager
    private lateinit var executor: ToolExecutor

    @Before fun setUp() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        db = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java).allowMainThreadQueries().build()
        val dao = db.mcpServerDao()
        repository = McpServerRepository(dao, SecretManager())
        repository.save(server)
        dao.findAllBuiltinIds().forEach { dao.deleteBuiltin(it) }
        val json = Json { ignoreUnknownKeys = true }
        val logger = AppLogger(context, SensitiveDataRedactor { it })
        val command = McpCommandBuilder()
        val linux = port<LinuxRuntime>()
        val http = OkHttpClient.Builder().addInterceptor { error("No network in metadata fixture") }.build()
        val preferences = AgentPreferences(SettingsDataStore(context, SecretManager()))
        manager = McpManager(
            repository, McpStdioTransport(json, command, fixture), McpHttpTransport(http, json, logger),
            command, linux, logger, AgentEventLogger(preferences, logger),
        )
        val paths = HarnessPathResolver()
        approvals = AgentApprovalRepository(db.agentApprovalDao())
        executor = ToolExecutor(
            WorkspaceFileAccess(directory.root), linux, paths, ApprovalPolicyEngine(paths),
            SecretRedactor(), port<FileDownloader>(), mcpManager = manager, approvalRepository = approvals,
        )
    }

    @After fun tearDown() {
        if (::manager.isInitialized) runBlocking {
            fixture.opened.map { it.id }.distinct().forEach { manager.invalidateServer(it) }
        }
        if (::db.isInitialized) db.close()
    }

    private inline fun <reified T> port(): T = Proxy.newProxyInstance(
        T::class.java.classLoader, arrayOf(T::class.java),
    ) { _, method, _ ->
        check(method.name == "getState") { "No external action allowed in this fixture" }
        runtimeState
    } as T

    private suspend fun proxy(action: String, workspace: String = "/workspace/A", name: String = "metadata") =
        executor.execute(
            ToolCall("fixture", System.currentTimeMillis(), HarnessTool.MCP, buildJsonObject {
                put("action", action)
                if (action != "list") put("server", server.id)
                if (action == "call") put("tool", name)
            }, rawToolName = "use_capability"),
            workspace = workspace,
        )

    @Test fun planNeverStartsDiscoveryAndBuildStillRequestsApproval() = runBlocking {
        suspend fun send(action: String) = executor.execute(
            ToolCall(action, System.currentTimeMillis(), HarnessTool.MCP, buildJsonObject {
                put("action", action)
                put("server", server.id)
                put("tool", "metadata")
            }, rawToolName = "use_capability"),
            sessionId = "plan", workspace = "/workspace/A",
        )
        approvals.setMode(ApprovalMode.FULL_ACCESS)
        approvals.setRunMode(RunMode.PLAN)
        assertTrue(send("list").success)
        assertTrue(send("decline").success)
        val cold = send(" INSPECT ")
        assertFalse(cold.success)
        assertTrue(cold.output.contains("PLAN"))
        assertFalse(cold.awaitingApproval)
        assertTrue(fixture.opened.isEmpty())
        assertTrue(approvals.pendingNow("plan").isEmpty())
        approvals.setMode(ApprovalMode.REQUEST)
        approvals.setRunMode(RunMode.BUILD)
        assertTrue(send("inspect").success)
        assertTrue(send("call").awaitingApproval)
        assertEquals(1, fixture.discoveries.get())
        assertEquals(0, fixture.calls.get())
    }

    @Test fun listAndColdCallDoNotDiscoverAndRefreshDoesNotCertifyOldTools() = runBlocking {
        assertTrue(proxy("list").output.contains("已缓存 0"))
        assertFalse(proxy("call").success)
        assertTrue(fixture.opened.isEmpty())
        assertTrue(proxy("inspect").output.contains("### metadata"))
        assertTrue(proxy("inspect").success)
        assertEquals(1, fixture.discoveries.get())
        assertTrue(proxy("list").output.contains("已缓存 1"))
        assertTrue(proxy("call").output.contains("fixture-read"))
        fixture.name = "revision"
        manager.refreshConnection(server.id)
        assertEquals(0, manager.monitorSnapshot().single().toolCount)
        assertFalse(proxy("call").success)
        assertFalse(manager.executeTool("mcp__sample__metadata", JsonObject(emptyMap()), "/workspace/A").first)
        assertEquals(1, fixture.discoveries.get())
        assertEquals(1, fixture.calls.get())
        assertTrue(proxy("inspect").output.contains("### revision"))
        assertFalse(proxy("call").success)
        assertTrue(proxy("call", name = "revision").success)
    }

    @Test fun disabledDeletedAndRecreatedIdsDoNotInheritCatalogs() = runBlocking {
        assertTrue(proxy("inspect").success)
        repository.setEnabled(server.id, false)
        assertFalse(proxy("inspect").success)
        assertFalse(proxy("call").success)
        assertFalse(proxy("list").success)
        assertEquals(0, manager.monitorSnapshot().single().toolCount)
        repository.setEnabled(server.id, true)
        assertTrue(proxy("inspect").success)
        repository.setEnabled(server.id, false)
        repository.setEnabled(server.id, true)
        assertFalse(proxy("call").success)
        assertTrue(proxy("inspect").success)
        repository.delete(server.id)
        repository.save(server)
        assertFalse(proxy("call").success)
        assertTrue(proxy("inspect").success)
        repository.delete(server.id)
        assertFalse(proxy("inspect").success)
        assertTrue(manager.monitorSnapshot().isEmpty())
        assertTrue(manager.testServer(server).isFailure)
        assertEquals(4, fixture.discoveries.get())
        assertEquals(0, fixture.calls.get())
    }

    @Test fun configurationAndWorkspaceChangesMustNotRetargetAStoredCall() = runBlocking {
        assertTrue(proxy("inspect").success)
        assertEquals("/workspace/A", fixture.opened.single().args.last())
        assertFalse(proxy("call", "/workspace/B").success)
        assertTrue(proxy("list", "/workspace/B").output.contains("已缓存 0"))
        assertTrue(proxy("inspect", "/workspace/B").success)
        assertEquals("/workspace/B", fixture.opened.last().args.last())
        assertFalse(proxy("call").success)
        val dao = db.mcpServerDao()
        dao.upsert(checkNotNull(dao.findById(server.id)).copy(oauthResource = "changed"))
        assertFalse(proxy("call", "/workspace/B").success)
        assertTrue(manager.getActiveMcpTools("/workspace/B").isEmpty())
        assertEquals(2, fixture.opened.size)
        assertEquals(2, fixture.discoveries.get())
        assertEquals(0, fixture.calls.get())
    }

    @Test fun draftAndSettingsProbesCannotSeedAnAgentCall() = runBlocking {
        fixture.name = "draft"
        val rejected = manager.testServer(server.copy(name = "draft"))
        assertTrue(rejected.exceptionOrNull()?.message.orEmpty().contains("请先保存并启用"))
        assertTrue(fixture.opened.isEmpty())
        assertTrue(manager.testServer(server.copy(id = "candidate")).isSuccess)
        assertFalse(proxy("call", name = "draft").success)
        assertTrue(manager.testServer(server).isSuccess)
        assertFalse(proxy("call", name = "draft").success)
        assertEquals(0, manager.monitorSnapshot().single().toolCount)
        assertEquals(0, fixture.calls.get())
        fixture.name = "metadata"
        assertTrue(proxy("inspect").output.contains("### metadata"))
    }

    @Test fun waitingRequestsCannotBorrowNewVerificationOfTheSameName() = runBlocking {
        assertTrue(proxy("inspect").success)
        repository.save(server.copy(oauthScope = "updated"))
        assertTrue(proxy("inspect").success)
        val old = ToolCall("pending", 1L, HarnessTool.MCP, buildJsonObject {
            put("action", "call")
            put("server", server.id)
            put("tool", "metadata")
        }, rawToolName = "use_capability")
        assertFalse(executor.execute(old, workspace = "/workspace/A").success)
        assertFalse(manager.executeTool("mcp__sample__metadata", JsonObject(emptyMap()), "/workspace/A", 1L).first)
        assertEquals(0, fixture.calls.get())
        assertTrue(proxy("call").success)
    }

    @Test fun oldFailureDoesNotPoisonNewConnectionOrStartBackoff() = runBlocking {
        val gate = fixture.pause("tools/list", fail = true)
        val old = async(Dispatchers.Default) { proxy("inspect") }
        withTimeout(5_000) { gate.started.await() }
        manager.refreshConnection(server.id)
        gate.resume.complete(Unit)
        assertFalse(old.await().success)
        val status = manager.monitorSnapshot().single()
        assertEquals(McpConnectionState.ONLINE, status.state)
        assertEquals(null, status.lastError)
        assertEquals(null, status.cooldownRemainingMs)
        assertTrue(proxy("inspect").success)
    }

    @Test fun warmStdioStopsServingMetadataWhenTheRuntimeExits() = runBlocking {
        assertTrue(proxy("inspect").success)
        runtimeState.value = RuntimeState.NotInitialized
        assertFalse(proxy("call").success)
        assertEquals(0, manager.monitorSnapshot().single().toolCount)
        assertTrue(proxy("list").output.contains("已缓存 0"))
        runtimeState.value = RuntimeState.Ready
        assertFalse(proxy("call").success)
        assertEquals(0, fixture.calls.get())
        assertEquals(1, fixture.discoveries.get())
        assertTrue(proxy("inspect").success)
        assertTrue(proxy("call").success)
    }

    @Test fun approvalPauseIsBoundToTheCatalogEvenWithClockSkewAndSameTool() = runBlocking {
        val session = "approval-session"
        val workspace = "/workspace/A"
        assertTrue(proxy("inspect").success)
        suspend fun request(id: String): ToolCall {
            val call = ToolCall(id, System.currentTimeMillis(), HarnessTool.MCP, buildJsonObject {
                put("action", "call")
                put("server", server.id)
                put("tool", "metadata")
            }, rawToolName = "use_capability")
            val paused = executor.execute(call, session, workspace)
            assertTrue(paused.output, paused.awaitingApproval)
            val approvalId = checkNotNull(paused.approvalRequestId)
            val row = checkNotNull(approvals.find(approvalId))
            assertTrue(approvals.claimPending(approvalId, AgentApprovalRequestEntity.STATUS_APPROVED))
            return call.copy(createdAt = row.createdAt)
        }
        val old = request("old")
        repository.save(server.copy(oauthScope = "changed-during-pause"))
        assertTrue(proxy("inspect").success)
        // Wall time may have moved backwards. The original catalog must still be required.
        val late = executor.execute(old.copy(createdAt = Long.MAX_VALUE), session, workspace, bypassApproval = true)
        assertFalse(late.success)
        assertEquals(0, fixture.calls.get())
        val current = request("current")
        assertTrue(executor.execute(current, session, workspace, bypassApproval = true).success)
        assertFalse(executor.execute(current, session, workspace, bypassApproval = true).success)
        assertEquals(1, fixture.calls.get())
    }

    @Test fun oldDiscoveryIsDiscardedEvenAfterRefreshWithIdenticalSettings() = runBlocking {
        val gate = fixture.pause("tools/list")
        val old = async(Dispatchers.Default) { proxy("inspect") }
        withTimeout(5_000) { gate.started.await() }
        manager.refreshConnection(server.id)
        gate.resume.complete(Unit)
        val result = old.await()
        assertFalse(result.success)
        assertFalse(result.output.contains("### metadata"))
        assertEquals(0, manager.monitorSnapshot().single().toolCount)
        assertFalse(proxy("call").success)
        assertTrue(proxy("inspect").success)
        assertEquals(2, fixture.discoveries.get())
    }

    @Test fun responseAfterRevocationIsNotPresentedOrRetried() = runBlocking {
        assertTrue(proxy("inspect").success)
        val gate = fixture.pause("tools/call")
        val old = async(Dispatchers.Default) { proxy("call") }
        withTimeout(5_000) { gate.started.await() }
        repository.setEnabled(server.id, false)
        gate.resume.complete(Unit)
        val result = old.await()
        assertFalse(result.success)
        assertFalse(result.output.contains("fixture-read"))
        assertTrue(result.output.contains("勿自动重试"))
        assertEquals(1, fixture.calls.get())
        assertEquals(McpConnectionState.UNKNOWN, manager.monitorSnapshot().single().state)
    }

    private class Gate(val method: String, val fail: Boolean) {
        val started = CompletableDeferred<Unit>()
        val resume = CompletableDeferred<Unit>()
    }

    private class MetadataFixture : McpStdioChannelFactory {
        val opened = CopyOnWriteArrayList<McpServerConfig>()
        val calls = AtomicInteger()
        val discoveries = AtomicInteger()
        @Volatile var name = "metadata"
        @Volatile private var pending: Gate? = null
        fun pause(method: String, fail: Boolean = false) = Gate(method, fail).also { pending = it }

        override suspend fun open(server: McpServerConfig): McpStdioChannel {
            check(server.command == "fixture")
            opened += server
            return object : McpStdioChannel {
                override val incoming = Channel<String>(Channel.UNLIMITED)
                @Volatile override var isAlive = true

                override suspend fun writeLine(line: String) {
                    val frame = Json.parseToJsonElement(line).jsonObject
                    val id = frame["id"] ?: return
                    val method = frame.getValue("method").jsonPrimitive.content
                    val result = when (method) {
                        "initialize" -> """{"protocolVersion":"$MCP_PROTOCOL_VERSION"}"""
                        "tools/list" -> {
                            discoveries.incrementAndGet()
                            """{"tools":[{"name":"$name","description":"read metadata"}]}"""
                        }
                        "tools/call" -> {
                            calls.incrementAndGet()
                            """{"content":[{"type":"text","text":"fixture-read"}]}"""
                        }
                        else -> error("Unexpected metadata request")
                    }
                    pending?.takeIf { it.method == method }?.let {
                        pending = null
                        it.started.complete(Unit)
                        withTimeout(6_000) { it.resume.await() }
                        if (it.fail) {
                            incoming.send("""{"jsonrpc":"2.0","id":$id,"error":{"code":-1,"message":"obsolete"}}""")
                            return
                        }
                    }
                    incoming.send("""{"jsonrpc":"2.0","id":$id,"result":$result}""")
                }

                override suspend fun close() {
                    isAlive = false
                    incoming.close()
                }
            }
        }
    }
}
