package top.wkbin.tianxuan.ui.chat

import org.junit.Assert.assertEquals
import org.junit.Test
import top.wkbin.tianxuan.core.database.AiModelEntity
import top.wkbin.tianxuan.core.model.AgentSkill
import top.wkbin.tianxuan.core.model.McpConnectionState
import top.wkbin.tianxuan.core.model.McpServerConfig

class ChatToolPresentationTest {
    private val profile = AiModelEntity("id", "test", "local", "example", createdAt = 1L)

    @Test fun profileReflectsProtocolNotToolAvailabilityOrApiKeyStatus() {
        val none: AiModelEntity? = null
        assertEquals(ChatToolProtocol.NO_PROFILE, none.chatToolProtocol())
        assertEquals(ChatToolProtocol.NATIVE, profile.chatToolProtocol())
        assertEquals(ChatToolProtocol.NATIVE, profile.copy(toolCallMode = "other").chatToolProtocol())
        assertEquals(ChatToolProtocol.DISABLED, profile.copy(toolCallMode = "DisAbled").chatToolProtocol())
        assertEquals(ChatToolProtocol.JSON, profile.copy(toolCallMode = "JSON").chatToolProtocol())
        assertEquals(ChatToolProtocol.PURE, profile.copy(toolCallMode = "JSON", pureChatMode = true).chatToolProtocol())
        assertEquals(ChatToolProtocol.PURE, profile.copy(toolCallMode = "disabled", pureChatMode = true).chatToolProtocol())
    }

    @Test fun onlyEnabledServersWithAnOnlineResultCount() {
        val servers = listOf(
            McpServerConfig("one", "Git"),
            McpServerConfig("two", "Custom", isEnabled = false),
            McpServerConfig("three", "Docs"),
            McpServerConfig("four", "Local"),
            McpServerConfig("five", "Test"),
        )
        val states = mapOf(
            "one" to McpConnectionState.ONLINE,
            "two" to McpConnectionState.ONLINE,
            "three" to McpConnectionState.CHECKING,
            "four" to McpConnectionState.OFFLINE,
            "deleted" to McpConnectionState.ONLINE,
        )
        assertEquals(1, servers.onlineEnabledCount(states))
        assertEquals(0, servers.onlineEnabledCount(emptyMap()))
    }

    @Test fun legacyNamesAndCaseNormalizedIdsAreRemovedUsingTheExistingPin() {
        assertEquals(CapabilityPin("my docs", true), setOf("my docs").pinKey("custom_17", "My docs"))
        assertEquals(CapabilityPin("User-ID", true), setOf("user-id").pinKey("User-ID", "Docs"))
        assertEquals(CapabilityPin("New", false), emptySet<String>().pinKey("New", "Docs"))
    }

    @Test fun unpinResolvesAliasAndNormalizesCaseWithoutRewritingOtherPins() {
        val pins = linkedSetOf("ＭＹ Docs", "VendorID")
        assertEquals(CapabilityPin("my docs", true), pins.normalizedPins().pinKey("custom_17", "My docs"))
        assertEquals(setOf("VendorID"), pins.withoutPin("custom_17", "My docs"))
        assertEquals(setOf("ＭＹ Docs"), pins.withoutPin("VendorId"))
        assertEquals(setOf("Other"), setOf("Other", "review").withoutPin("doc_1", "Docs", "/Review"))
    }

    @Test fun disablingSuppressesOnlyTheAutomaticAdditionAndReenablingUsesTheOriginalPin() {
        val skill = AgentSkill("ProjectReview", "Map Review", "", "guide", "/review", isEnabled = false)
        val pins = linkedSetOf("projectreview", "未知", "Docs")
        val manual = "  @ProjectReview  keep my draft\n"
        assertEquals(manual, appendPinnedMentions(manual, setOf("review"), listOf(skill), emptyList()))
        assertEquals("read", appendPinnedMentions("read", setOf("ＭＡＰ Review"), listOf(skill), emptyList()))
        assertEquals("read @未知 @Docs", appendPinnedMentions("read", pins, listOf(skill), emptyList()))
        val enabled = listOf(skill.copy(isEnabled = true))
        assertEquals("read @projectreview @未知 @Docs", appendPinnedMentions("read", pins, enabled, emptyList()))
        assertEquals(manual + " @未知 @Docs", appendPinnedMentions(manual, pins, enabled, emptyList()))
        val typed = "check ＠Ｍap Review, please"
        assertEquals(typed, appendPinnedMentions(typed, setOf("map review"), enabled, emptyList()))
    }

    @Test fun ambiguousPinsDoNotDisableOtherSkillsOrServices() {
        val skill = AgentSkill("first", "Shared", "", "guide", isEnabled = false)
        val enabled = skill.copy(id = "second", isEnabled = true)
        val server = McpServerConfig("Shared", "MCP docs")
        val pins = setOf("shared")
        assertEquals("ask @shared", appendPinnedMentions("ask", pins, listOf(skill, enabled), emptyList()))
        assertEquals("ask @shared", appendPinnedMentions("ask", pins, listOf(skill), listOf(server)))
    }

    @Test fun reasoningChoosesAutomaticForAnUnspecifiedProfileInsteadOfInventingMedium() {
        assertEquals(ReasoningChoice.AUTO, profile.reasoningChoice())
        assertEquals(ReasoningChoice.AUTO, profile.copy(reasoningEffort = "high").reasoningChoice())
        assertEquals(ReasoningChoice.OFF, profile.copy(reasoningMode = "DISABLED", reasoningEffort = "max").reasoningChoice())
        assertEquals(ReasoningChoice.EXTREME, profile.copy(reasoningMode = "enabled", reasoningEffort = "extreme").reasoningChoice())
        ReasoningChoice.entries.forEach { choice ->
            assertEquals(choice, profile.copy(reasoningMode = choice.mode, reasoningEffort = choice.effort).reasoningChoice())
        }
    }
}
