package top.wkbin.tianxuan.ui.chat

import org.junit.Assert.assertEquals
import org.junit.Test
import top.wkbin.tianxuan.core.database.AiModelEntity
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
