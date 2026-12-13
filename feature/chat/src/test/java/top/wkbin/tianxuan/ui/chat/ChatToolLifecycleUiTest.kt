// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.ui.theme.ThemeStyle
import top.wkbin.tianxuan.ui.theme.TianXuanTheme

/** Local transcript fixtures only: no provider, service, device commands or automatic retries. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "en-rUS-w540dp-h960dp-xhdpi")
class ChatToolLifecycleUiTest {
    @get:Rule val compose = createComposeRule()

    private val prompt = UserMessage("prompt", 100L, "Preview")
    private val read = ToolCall("call", 101L, HarnessTool.READ, buildJsonObject { put("path", "example.md") })
    private var transcript by mutableStateOf<List<HarnessMessage>>(listOf(prompt, read))
    private var running by mutableStateOf(true)
    private var noticeWarning by mutableStateOf<String?>(null)

    private fun render() {
        compose.setContent {
            CompositionLocalProvider(LocalAgentNoticeWarning provides noticeWarning) {
                TianXuanTheme(style = ThemeStyle.MATERIAL_YOU, darkTheme = false, dynamicColor = false) {
                    chatContent()
                }
            }
        }
    }

    @androidx.compose.runtime.Composable
    private fun chatContent() {
        ChatPaneContent(
            modifier = Modifier.fillMaxSize(), messages = transcript, sessionId = "test",
            chatScroll = rememberChatScrollState("test"), running = running, status = "New response",
            thinkingExpanded = false, thinkingLive = false, liveThinkingMessageId = null,
            toolResults = rememberChatToolResults(transcript),
            workspace = "", onOpenFile = null, onEditMessage = {}, onDeleteMessage = {},
            error = null, onClearError = {}, matchingCommands = emptyList(), queuedPrompts = emptyList(),
            onEditQueuedPrompt = {}, onRemoveQueuedPrompt = {}, sendMode = ComposerSendMode.NEXT_RUN,
            input = "", onInputChanged = {}, onApplyCommand = {}, onSend = { error("no send") },
            onStop = { error("no stop") }, lastAssistantMessageId = null, onRegenerate = {},
            onCreateBranch = {}, onRetryTool = { error("no retry") }, onAddStarter = {}, onChooseModel = {},
        )
    }

    @Test fun aNoticeProblemDoesNotReplaceProgressOrFollowANonRunningChat() {
        val warning = "Notifications are off for this run."
        render()
        compose.onNodeWithText(warning).assertDoesNotExist()
        compose.runOnIdle { noticeWarning = warning }
        compose.onNodeWithText(warning).assertIsDisplayed()
        compose.onNodeWithText("read: example.md").assertIsDisplayed()
        compose.runOnIdle { running = false }
        compose.onNodeWithText(warning).assertDoesNotExist()
        compose.runOnIdle { running = true; noticeWarning = null }
        compose.onNodeWithText(warning).assertDoesNotExist()
    }

    @Test fun aNewPromptDoesNotRestartAnOldToolOrUseItsTimer() {
        render()
        compose.onNodeWithText("read: example.md").assertIsDisplayed()
        compose.runOnIdle { transcript = transcript + UserMessage("next", 102L, "Next") }
        compose.onNodeWithText("New response").assertIsDisplayed()
        compose.onNodeWithText("read: example.md").assertDoesNotExist()
        compose.onNodeWithText("No result").assertIsDisplayed()
        compose.runOnIdle { transcript = transcript + ToolResult("done", 103L, read.id, true, "ok") }
        compose.onNodeWithText("No result").assertDoesNotExist()
        compose.onNodeWithContentDescription("Tool succeeded", useUnmergedTree = true).assertIsDisplayed()
    }

    @Test fun stoppedDelegationDoesNotKeepReportingParallelWork() {
        transcript = listOf(prompt, read.copy(tool = HarnessTool.SUBAGENT, args = buildJsonObject { put("prompt", "Summarize") }))
        render()
        compose.onNodeWithText("Running in parallel").assertIsDisplayed()
        compose.runOnIdle { running = false }
        compose.onNodeWithText("Running in parallel").assertDoesNotExist()
        compose.onNodeWithText("No result").assertIsDisplayed()
    }

    @Test fun replacingAResultWithEqualOutputLengthUpdatesTheVisibleState() {
        running = false
        val previous = ToolResult("r", 103L, read.id, true, "ok")
        transcript = listOf(prompt, read, previous)
        render()
        compose.onNodeWithContentDescription("Tool succeeded", useUnmergedTree = true).assertIsDisplayed()
        compose.runOnIdle {
            transcript = listOf(prompt, read, previous.copy(success = false, output = "??",
                metadata = mapOf("errorCode" to "TOOL_OUTCOME_UNKNOWN")))
        }
        compose.onNodeWithContentDescription("Tool succeeded", useUnmergedTree = true).assertDoesNotExist()
        compose.onNodeWithText("Verify outcome").assertIsDisplayed()
    }
}
