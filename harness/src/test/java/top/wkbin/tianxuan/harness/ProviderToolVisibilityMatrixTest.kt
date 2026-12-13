package top.wkbin.tianxuan.harness

import java.net.Proxy
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import top.wkbin.tianxuan.core.model.ApprovalMode
import top.wkbin.tianxuan.core.model.McpToolInfo
import top.wkbin.tianxuan.core.network.FileDownloader
import top.wkbin.tianxuan.core.security.SecretRedactor
import top.wkbin.tianxuan.harness.session.ApiMessageProjector
import top.wkbin.tianxuan.harness.validation.ToolSchemaValidator
import top.wkbin.tianxuan.runtime.LinuxRuntime

/**
 * Exercise all three real wire adapters, normalizer, turn runner, schema, approval,
 * dispatcher, ToolExecutor and result projection. The model is a loopback stub;
 * the only workspace is a JUnit fixture. No device, shell or remote MCP access.
 */
class ProviderToolVisibilityMatrixTest {
    private enum class Wire(val endpoint: String) {
        CHAT("/v1/chat/completions"), RESPONSES("/v1/responses"), MESSAGES("/v1/messages"),
    }

    private val server = MockWebServer()
    private val json = Json { ignoreUnknownKeys = true }
    private val http = OkHttpClient.Builder().proxy(Proxy.NO_PROXY).callTimeout(10, TimeUnit.SECONDS).build()
    private val runner = TurnRunner(ProviderResponseNormalizer(json))
    private val policy = ApprovalPolicyEngine(HarnessPathResolver())
    private val dispatcher = ToolRoundDispatcher()
    private val readArgs = """{"path":"manual.txt"}"""
    private val value = "TX_TEST_READ_RESULT_758"
    @get:Rule val fixture = TemporaryFolder()
    private val manual by lazy { fixture.newFile("manual.txt").apply { writeText(value) } }
    private val executor by lazy {
        ToolExecutor(
            fileAccess = WorkspaceFileAccess(fixture.root),
            linuxRuntime = unusedPort<LinuxRuntime>(),
            pathResolver = HarnessPathResolver(),
            approvalPolicyEngine = policy,
            secretRedactor = SecretRedactor(),
            fileDownloader = unusedPort<FileDownloader>(),
        )
    }

    private inline fun <reified T> unusedPort(): T = java.lang.reflect.Proxy.newProxyInstance(
        T::class.java.classLoader, arrayOf(T::class.java),
    ) { _, method, _ -> error("Unexpected external action: " + method.name) } as T

    private val catalog = ProviderClient.buildDynamicTools()
    private val expectedText = ProviderClient.buildToolsTextDescription(catalog)

    @Before fun start() = server.start()
    @After fun stop() = server.shutdown()

    @Test fun chatNative() = readRoundTrip(Wire.CHAT, ToolCallMode.NATIVE)
    @Test fun responsesNative() = readRoundTrip(Wire.RESPONSES, ToolCallMode.NATIVE)
    @Test fun messagesNative() = readRoundTrip(Wire.MESSAGES, ToolCallMode.NATIVE)
    @Test fun chatText() = readRoundTrip(Wire.CHAT, ToolCallMode.JSON_TEXT)
    @Test fun responsesText() = readRoundTrip(Wire.RESPONSES, ToolCallMode.JSON_TEXT)
    @Test fun messagesText() = readRoundTrip(Wire.MESSAGES, ToolCallMode.JSON_TEXT)

    @Test fun chatDisabled() = suppressed(Wire.CHAT, ToolCallMode.DISABLED, false)
    @Test fun responsesDisabled() = suppressed(Wire.RESPONSES, ToolCallMode.DISABLED, false)
    @Test fun messagesDisabled() = suppressed(Wire.MESSAGES, ToolCallMode.DISABLED, false)
    @Test fun chatPureNative() = suppressed(Wire.CHAT, ToolCallMode.NATIVE, true)
    @Test fun responsesPureNative() = suppressed(Wire.RESPONSES, ToolCallMode.NATIVE, true)
    @Test fun messagesPureNative() = suppressed(Wire.MESSAGES, ToolCallMode.NATIVE, true)
    @Test fun chatPureText() = suppressed(Wire.CHAT, ToolCallMode.JSON_TEXT, true)
    @Test fun responsesPureText() = suppressed(Wire.RESPONSES, ToolCallMode.JSON_TEXT, true)
    @Test fun messagesPureText() = suppressed(Wire.MESSAGES, ToolCallMode.JSON_TEXT, true)

    @Test
    fun requestedMutationStopsAtApproval() = runBlocking {
        val config = config(Wire.CHAT, ToolCallMode.NATIVE)
        val answer = native(Wire.CHAT, "write", """{"path":"manual.txt","content":"do-not-write"}""")
        val result = request(Wire.CHAT, config, messages(), answer)
        val spec = result.toolCalls.single()
        val args = json.parseToJsonElement(spec.argumentsJson).jsonObject
        val tool = HarnessApiMapper.toolByName(spec.name)
        assertEquals(HarnessTool.WRITE, tool)
        assertTrue(ToolSchemaValidator.problemsFor(spec.name, args).isEmpty())
        assertTrue(policy.decide(ApprovalMode.REQUEST, tool, args, "/workspace/fixture").required)
        assertCatalog(Wire.CHAT, take(Wire.CHAT), ToolCallMode.NATIVE)
        assertEquals(value, manual.readText())
        val pending = executor.execute(
            ToolCall(spec.id, 1L, tool, args), sessionId = "fixture", allowApprovalRequest = false,
        )
        assertFalse(pending.success)
        assertTrue(pending.approvalDeferred)
        assertEquals(value, manual.readText())
    }

    private fun config(wire: Wire, mode: ToolCallMode, pure: Boolean = false) = ModelConfig(
        name = "offline-test", provider = if (wire == Wire.MESSAGES) "Anthropic" else "OpenAI",
        protocol = if (wire == Wire.MESSAGES) ApiProtocol.ANTHROPIC else ApiProtocol.OPENAI,
        responseApiEnabled = wire == Wire.RESPONSES, model = "offline-model",
        apiKey = "placeholder", baseUrl = server.url("/v1").toString().removeSuffix("/"),
        toolCallMode = mode, pureChatMode = pure,
        dynamicMcpTools = listOf(McpToolInfo("private_fixture", "unused", "private_fixture_read", "unused")),
    )

    private fun messages() = listOf(
        ApiMessage(role = "system", content = "Use only the available tools."),
        ApiMessage(role = "system", content = "Earlier summary: sample task."),
        ApiMessage(role = "user", content = "Read the manual."),
    )

    private fun readRoundTrip(wire: Wire, mode: ToolCallMode) = runBlocking {
        val config = config(wire, mode)
        val conversation = messages().toMutableList()
        val answer = if (mode == ToolCallMode.NATIVE) native(wire) else text(wire, marker())
        val events = mutableListOf<String>()
        var id = ""
        val turn = runner.run(
            toolsEnabled = true,
            callProvider = {
                val result = request(wire, config, conversation, answer)
                TurnProviderOutcome.Success(result, result.content.orEmpty())
            },
            persistAssistant = { events += "assistant"; assertEquals(1, it.toolCalls.size) },
            consumeFollowUps = { error("Expected a tool") },
            enforceToolLimit = { calls, _ -> calls },
            executeTools = { calls, _ ->
                dispatcher.dispatch(calls, isParallelSafe = { it.name == "read" }) { spec, _ ->
                    val args = json.parseToJsonElement(spec.argumentsJson).jsonObject
                    assertEquals("read", spec.name)
                    assertEquals(HarnessTool.READ, HarnessApiMapper.toolByName(spec.name))
                    assertTrue(ToolSchemaValidator.problemsFor(spec.name, args).isEmpty())
                    assertFalse(policy.decide(ApprovalMode.REQUEST, HarnessTool.READ, args, "/workspace/fixture").required)
                    id = spec.id
                    assertTrue(id.isNotBlank())
                    assertEquals(manual.name, args.getValue("path").jsonPrimitive.content)
                    val call = ToolCall(id, 1L, HarnessTool.READ, args)
                    val result = executor.execute(call, sessionId = "fixture")
                    assertTrue(result.output, result.success)
                    assertEquals(call.id, result.toolCallId)
                    events += "read:" + result.output
                    conversation += ApiMessageProjector.project(
                        listOf(call, result),
                        toolCallMode = mode, visionEnabled = false,
                    )
                }
                true
            },
        )
        assertEquals(TurnOutcome.Continue(1, toolsHadSuccess = true), turn)
        assertEquals(listOf("assistant", "read:$value"), events)
        assertEquals(0, dispatcher.activeScopeCount())
        val first = take(wire)
        assertCatalog(wire, first, mode)
        assertFalse(first.toString().contains(value))
        val followUp = request(wire, config, conversation, text(wire, "Noted."))
        assertEquals("Noted.", followUp.content)
        val second = take(wire)
        if (mode == ToolCallMode.JSON_TEXT) {
            val field = if (wire == Wire.RESPONSES) "input" else "messages"
            val history = second.getValue(field).jsonArray
            val call = history[history.lastIndex - 1].jsonObject
            val result = history.last().jsonObject
            assertEquals("assistant", call.getValue("role").jsonPrimitive.content)
            assertEquals("user", result.getValue("role").jsonPrimitive.content)
            fun unpack(item: JsonObject): String {
                val content = item.getValue("content")
                return if (content is JsonPrimitive) content.content else {
                    content.jsonArray.single().jsonObject.getValue("text").jsonPrimitive.content
                }
            }
            assertEquals(marker(), unpack(call))
            assertTrue(unpack(result).contains("read"))
            assertTrue(unpack(result).endsWith(value))
            assertFalse("tools" in second)
            return@runBlocking
        }
        val reply = when (wire) {
            Wire.CHAT -> second.getValue("messages").jsonArray.last().jsonObject
            Wire.RESPONSES -> second.getValue("input").jsonArray.last().jsonObject
            Wire.MESSAGES -> second.getValue("messages").jsonArray.last()
                .jsonObject.getValue("content").jsonArray.single().jsonObject
        }
        val idField = when (wire) {
            Wire.CHAT -> "tool_call_id"
            Wire.RESPONSES -> "call_id"
            Wire.MESSAGES -> "tool_use_id"
        }
        assertEquals(id, reply.getValue(idField).jsonPrimitive.content)
        assertEquals(value, reply.getValue(if (wire == Wire.RESPONSES) "output" else "content").jsonPrimitive.content)
    }

    private fun suppressed(wire: Wire, mode: ToolCallMode, pure: Boolean) = runBlocking {
        val config = config(wire, mode, pure)
        for (answer in listOf(native(wire), text(wire, marker()))) {
            val outcome = runner.run(
                toolsEnabled = !config.pureChatMode && config.toolCallMode != ToolCallMode.DISABLED,
                callProvider = {
                    val result = request(wire, config, messages(), answer)
                    TurnProviderOutcome.Success(result, result.content.orEmpty())
                },
                persistAssistant = { assertTrue(it.toolCalls.isEmpty()) },
                consumeFollowUps = { 0 },
                enforceToolLimit = { _, _ -> error("Suppressed call reached limit check") },
                executeTools = { _, _ -> error("Suppressed call reached execution") },
            )
            assertEquals(TurnOutcome.Complete, outcome)
            val body = take(wire)
            assertFalse("tools" in body)
            assertFalse("tool_choice" in body)
            assertFalse(body.toString().contains("- read:"))
            assertFalse(body.toString().contains("- use_capability:"))
        }
    }

    private fun assertCatalog(wire: Wire, body: JsonObject, mode: ToolCallMode) {
        val names = catalog.map { it.function.name }
        assertTrue(names.containsAll(listOf("read", "use_capability")))
        assertEquals(names.size, names.toSet().size)
        if (mode == ToolCallMode.NATIVE) {
            val functions = body.getValue("tools").jsonArray.map {
                if (wire == Wire.CHAT) it.jsonObject.getValue("function").jsonObject else it.jsonObject
            }
            assertEquals(names, functions.map { it.getValue("name").jsonPrimitive.content })
            val schema = if (wire == Wire.MESSAGES) "input_schema" else "parameters"
            assertEquals(catalog.map { it.function.parameters }, functions.map { it.getValue(schema) })
        } else {
            assertFalse("tools" in body)
            val prompt = when (wire) {
                Wire.CHAT -> body.getValue("messages").jsonArray.filter {
                    it.jsonObject.getValue("role").jsonPrimitive.content == "system"
                }.joinToString("\n") { it.jsonObject.getValue("content").jsonPrimitive.content }
                Wire.RESPONSES -> body.getValue("instructions").jsonPrimitive.content
                Wire.MESSAGES -> body.getValue("system").jsonPrimitive.content
            }
            assertTrue(prompt.contains(expectedText))
            assertEquals(prompt.indexOf(expectedText), prompt.lastIndexOf(expectedText))
        }
    }

    private suspend fun request(wire: Wire, model: ModelConfig, messages: List<ApiMessage>, reply: String): ChatResult {
        server.enqueue(MockResponse().setBody(reply))
        val history = sanitizeApiTranscript(messages)
        return when (wire) {
            Wire.CHAT -> ChatApi(http, json).chat(model, history)
            Wire.RESPONSES -> ResponsesApi(http, json).chat(model, history)
            Wire.MESSAGES -> AnthropicApi(http, json).chat(model, history)
        }
    }

    private fun take(wire: Wire): JsonObject {
        val request = requireNotNull(server.takeRequest(3, TimeUnit.SECONDS))
        assertEquals(wire.endpoint, request.path)
        val body = request.body.readUtf8()
        assertFalse("Raw dynamic MCP metadata should not enter requests", body.contains("private_fixture"))
        return json.parseToJsonElement(body).jsonObject
    }

    private fun marker() = """[[tool_call]]{"name":"read","arguments":$readArgs}[[/tool_call]]"""

    private fun text(wire: Wire, value: String): String {
        val content = JsonPrimitive(value)
        return when (wire) {
            Wire.CHAT -> """{"choices":[{"message":{"role":"assistant","content":$content}}]}"""
            Wire.RESPONSES -> """{"object":"response","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":$content}]}]}"""
            Wire.MESSAGES -> """{"content":[{"type":"text","text":$content}]}"""
        }
    }

    private fun native(wire: Wire, name: String = "read", args: String = readArgs): String {
        val encoded = JsonPrimitive(args)
        return when (wire) {
            Wire.CHAT -> """{"choices":[{"message":{"role":"assistant","content":"Noted.","tool_calls":[{"id":"call_1","type":"function","function":{"name":"$name","arguments":$encoded}}]}}]}"""
            Wire.RESPONSES -> """{"object":"response","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Noted."}]},{"type":"function_call","call_id":"call_1","name":"$name","arguments":$encoded}]}"""
            Wire.MESSAGES -> """{"content":[{"type":"text","text":"Noted."},{"type":"tool_use","id":"call_1","name":"$name","input":$args}]}"""
        }
    }
}
