package top.wkbin.tianxuan.harness.events

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AgentSkillEntity
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.McpServerEntity
import top.wkbin.tianxuan.core.model.McpToolInfo
import top.wkbin.tianxuan.core.security.SecretManager
import top.wkbin.tianxuan.harness.CapabilityEvent
import top.wkbin.tianxuan.harness.ModelConfig
import top.wkbin.tianxuan.harness.ToolCallMode
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.projection.LiveMessagePort

/**
 * @提及 能力事件写入器测试：真实 Room 的技能仓储 + 内存端口，
 * 验证技能与 MCP 两类事件的命中、幂等（同消息不重复）与静态清单状态。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CapabilityEventWriterTest {

    private class RecordingPort : LiveMessagePort {
        val appended = mutableListOf<Pair<String, top.wkbin.tianxuan.harness.HarnessMessage>>()
        val snapshots = mutableMapOf<String, MutableList<top.wkbin.tianxuan.harness.HarnessMessage>>()

        override suspend fun append(sessionId: String, message: top.wkbin.tianxuan.harness.HarnessMessage) {
            appended += sessionId to message
            snapshots.getOrPut(sessionId) { mutableListOf() }.add(message)
        }

        override suspend fun publishPersisted(sessionId: String, message: top.wkbin.tianxuan.harness.HarnessMessage) {
            append(sessionId, message)
        }

        override fun snapshot(sessionId: String): List<top.wkbin.tianxuan.harness.HarnessMessage> =
            snapshots[sessionId]?.toList().orEmpty()
    }

    private lateinit var database: AppDatabase
    private lateinit var port: RecordingPort
    private lateinit var writer: CapabilityEventWriter

    @Before
    fun setUp() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        database = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java)
            .allowMainThreadQueries()
            .build()
        port = RecordingPort()
        writer = CapabilityEventWriter(
            port = port,
            skillRepository = top.wkbin.tianxuan.core.database.AgentSkillRepository(database.agentSkillDao()),
            mcpServerRepository = top.wkbin.tianxuan.core.database.McpServerRepository(
                database.mcpServerDao(),
                SecretManager(),
            ),
        )
    }

    @After
    fun tearDown() {
        database.close()
    }

    private suspend fun seedSkill(id: String, name: String = id, trigger: String? = "/$id", enabled: Boolean = true) {
        database.agentSkillDao().upsert(
            AgentSkillEntity(
                id = id,
                name = name,
                description = "$name 描述",
                systemPrompt = "提示",
                triggerCommand = trigger,
                iconName = "Code",
                isEnabled = enabled,
                isBuiltin = true,
                isImmutable = false,
                category = "通用",
                resourcePath = null,
            ),
        )
    }

    private val model = ModelConfig(
        name = "m",
        provider = "p",
        model = "gpt-x",
        baseUrl = "https://example.com",
        apiKey = null,
        dynamicMcpTools = listOf(
            McpToolInfo(serverId = "fs", serverName = "文件服务", name = "cat", description = "读文件"),
        ),
    )

    @Test
    fun `writes skill events for mentioned skills only`() = runBlocking {
        seedSkill("coder")
        seedSkill("reviewer", enabled = false)

        writer.writeIfMentioned("s1", "um1", setOf("@coder".removePrefix("@")), model)

        val events = port.appended.map { it.second }.filterIsInstance<CapabilityEvent>()
        assertEquals(1, events.size)
        assertEquals(CapabilityEvent.Kind.SKILL, events[0].kind)
        assertEquals("skill:um1:coder", events[0].id)
    }

    @Test
    fun `disabled skill and pure chat never claim skill activation`() = runBlocking {
        seedSkill("reviewer", enabled = false)
        seedSkill("writer")
        writer.writeIfMentioned("s1", "um1", setOf("reviewer"), model)
        writer.writeIfMentioned("s2", "um2", setOf("writer"), model.copy(pureChatMode = true))
        assertTrue(port.appended.isEmpty())
    }

    @Test
    fun `skill card follows the full mention not the generic prefix`() = runBlocking {
        seedSkill("short", name = "Map")
        seedSkill("long", name = "Map review")
        port.snapshots["s1"] = mutableListOf(UserMessage("um1", 1L, "＠ＭＡＰ review。"))
        writer.writeIfMentioned("s1", "um1", setOf("map"), model)
        assertEquals("skill:um1:long", port.appended.single().second.id)
    }

    @Test
    fun `is idempotent for the same user message`() = runBlocking {
        seedSkill("coder")
        val names = setOf("coder")
        writer.writeIfMentioned("s1", "um1", names, model)
        writer.writeIfMentioned("s1", "um1", names, model)

        assertEquals(1, port.appended.size)
    }

    @Test
    fun `orphaned MCP snapshot does not claim a live connection`() = runBlocking {
        val mountedModel = model
        writer.writeIfMentioned("s1", "um1", setOf("fs"), mountedModel)
        val first = port.appended.single().second as CapabilityEvent
        assertEquals(CapabilityEvent.Kind.MCP, first.kind)
        assertEquals("未核实本地配置，不能确认可用", first.details)

        // 重新写入时视为已知事件，不重复追加
        writer.writeIfMentioned("s1", "um1", setOf("fs"), mountedModel)
        assertEquals(1, port.appended.size)
    }

    @Test fun configuredAndDisabledEntriesNeverImplyDiscoveryOrExposeDetails() = runBlocking {
        val dao = database.mcpServerDao()
        val entry = McpServerEntity(
            id = "fs", name = "文件服务", description = "private fixture", transportType = "STDIO",
            command = "unused", argsCiphertext = "", envCiphertext = "", serverUrl = "",
            isEnabled = true, isBuiltin = false,
        )
        dao.upsert(entry)
        dao.upsert(entry.copy(id = "other", name = "other"))
        val duplicate = model.copy(dynamicMcpTools = model.dynamicMcpTools + model.dynamicMcpTools)
        writer.writeIfMentioned("s1", "first", setOf("fs", "other"), duplicate)
        val events = port.appended.map { it.second as CapabilityEvent }.associateBy { it.id }
        assertEquals("未核验可用性，清单记录 1 个工具", events.getValue("mcp:first:fs").details)
        assertEquals("清单未列出工具，未发起检测", events.getValue("mcp:first:other").details)
        dao.setEnabled("fs", false)
        writer.writeIfMentioned("s1", "second", setOf("fs"), model)
        assertEquals("本地已停用", (port.appended.last().second as CapabilityEvent).details)
    }

    @Test fun emptyProxySnapshotAndDisabledToolsNeverProduceMcpEvents() = runBlocking {
        writer.writeIfMentioned("s1", "a", setOf("fs"), model.copy(dynamicMcpTools = emptyList()))
        writer.writeIfMentioned("s1", "b", setOf("fs"), model.copy(toolCallMode = ToolCallMode.DISABLED))
        writer.writeIfMentioned("s1", "c", setOf("fs"), model.copy(pureChatMode = true))
        assertTrue(port.appended.isEmpty())
    }

    @Test
    fun `no mention produces nothing`() = runBlocking {
        seedSkill("coder")
        writer.writeIfMentioned("s1", "um1", emptySet(), model)
        assertTrue(port.appended.isEmpty())
    }
}
