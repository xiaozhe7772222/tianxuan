package top.wkbin.tianxuan.harness.subagent

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.ApiToolCallSpec
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ModelConfig
import top.wkbin.tianxuan.harness.SkillSuggestion
import top.wkbin.tianxuan.harness.TextToolCallCodec
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolCallMode
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage

class SubagentLaneRunnerTest {

    private val model = ModelConfig("preview", "mock", "sample", "https://example.invalid", null)
    private val toolFreeModels = listOf(
        model.copy(toolCallMode = ToolCallMode.DISABLED),
        model.copy(pureChatMode = true),
        model.copy(pureChatMode = true, toolCallMode = ToolCallMode.JSON_TEXT),
    )
    private val native = listOf(ApiToolCallSpec("native", "read", """{"path":"notes.txt"}"""))
    private val answer = TextToolCallCodec.normalize(Json, "摘要：两项结论。")
    private val marked = TextToolCallCodec.normalize(
        Json,
        "摘要如下。" + TextToolCallCodec.encodeCall("read", """{"path":"outline.txt"}"""),
    )

    @Test
    fun `tool free lanes neither dispatch nor accept unsolicited native calls`() {
        toolFreeModels.forEach { selected ->
            assertTrue(dispatchableLaneCalls(selected, native, answer).isEmpty())
        }
        assertFalse(judgeSubagentConclusion(answer.displayText, native, answer).accepted)
    }

    @Test
    fun `tool free lanes reject text calls even when a normal answer is attached`() {
        assertEquals("read", marked.calls.single().name)
        toolFreeModels.forEach { selected ->
            assertTrue(dispatchableLaneCalls(selected, emptyList(), marked).isEmpty())
            assertTrue(dispatchableLaneCalls(selected, native, marked).isEmpty())
        }
        assertFalse(judgeSubagentConclusion(marked.displayText, emptyList(), marked).accepted)
    }

    @Test
    fun `tool free lanes still accept plain conclusions`() {
        toolFreeModels.forEach { selected ->
            assertTrue(dispatchableLaneCalls(selected, emptyList(), answer).isEmpty())
        }
        assertTrue(judgeSubagentConclusion(answer.displayText, emptyList(), answer).accepted)
    }

    @Test
    fun `enabled lanes keep original structured precedence and text fallback`() {
        listOf(model, model.copy(toolCallMode = ToolCallMode.JSON_TEXT)).forEach { selected ->
            assertEquals(native, dispatchableLaneCalls(selected, native, answer))
            assertEquals(native, dispatchableLaneCalls(selected, native, marked))
            assertEquals(marked.calls, dispatchableLaneCalls(selected, emptyList(), marked))
        }
    }

    @Test
    fun `isolated messages omit parent history and dangling parent tool call`() {
        val messages = listOf(
            UserMessage("parent-user", 1L, "父任务"),
            AssistantText("parent-assistant", 2L, "父回复"),
            ToolCall("delegate", 3L, HarnessTool.SUBAGENT, JsonObject(emptyMap())),
            UserMessage("child-user", 4L, "子任务"),
            ToolResult("child-result", 5L, "read-call", true, "读取完成"),
        )

        val result = isolatedProviderMessages(messages, "子智能体系统提示", forceFinalAnswer = false)

        assertEquals(listOf("system", "user", "tool"), result.map { it.role })
        assertEquals("子任务", result[1].content)
        assertFalse(result.any { it.content == "父任务" || it.content == "父回复" })
        assertFalse(result.any { it.tool_calls?.any { call -> call.id == "delegate" } == true })
    }

    @Test
    fun `isolated messages drop ui only skill suggestions`() {
        val result = isolatedProviderMessages(
            messages = listOf(
                UserMessage("child-user", 1L, "task"),
                SkillSuggestion(
                    id = "s1",
                    createdAt = 2L,
                    action = "create",
                    skillName = "demo",
                    description = "demo skill",
                    systemPrompt = "demo prompt",
                ),
            ),
            systemPrompt = "system prompt",
            forceFinalAnswer = false,
        )
        assertEquals(listOf("system", "user"), result.map { it.role })
    }

    @Test
    fun `final round system prompt forces a direct conclusion`() {
        val result = isolatedProviderMessages(
            messages = listOf(UserMessage("child-user", 1L, "请分析")),
            systemPrompt = "子智能体系统提示",
            forceFinalAnswer = true,
        )

        assertTrue(result.first().content.orEmpty().contains("禁止继续调用工具"))
        assertTrue(result.first().content.orEmpty().contains("直接输出结论"))
    }

    @Test
    fun `final round rejects textual or structured tool calls as conclusions`() {
        val json = Json { isLenient = true }
        val textual = TextToolCallCodec.normalize(
            json,
            """说明文字<vendor_tool_call>{"name":"read","arguments":{"path":"a.kt"}}</vendor_tool_call>""",
        )
        val plain = TextToolCallCodec.normalize(json, "分析完成")

        assertFalse(isDirectSubagentConclusion(textual.displayText, emptyList(), textual))
        assertFalse(
            isDirectSubagentConclusion(
                "仍想调用工具",
                listOf(ApiToolCallSpec("native", "read", "{}")),
                plain,
            ),
        )
        assertTrue(isDirectSubagentConclusion("分析完成", emptyList(), plain))
    }

    @Test
    fun `subagent uses configured round budget instead of forcing round twelve`() {
        assertFalse(shouldForceSubagentFinalAnswer(round = 11, maxRounds = 100))
        assertFalse(shouldForceSubagentFinalAnswer(round = 98, maxRounds = 100))
        assertTrue(shouldForceSubagentFinalAnswer(round = 99, maxRounds = 100))
        assertTrue(shouldForceSubagentFinalAnswer(round = 11, maxRounds = 12))
    }
}
