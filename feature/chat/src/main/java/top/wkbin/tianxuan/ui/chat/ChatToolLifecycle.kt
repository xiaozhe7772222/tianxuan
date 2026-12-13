// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage

/** The previous count/length cache mixed equal-sized results across sessions and branches. */
@Composable
internal fun rememberChatToolResults(messages: List<HarnessMessage>): Map<String, ToolResult> {
    val results = remember(messages) { messages.filterIsInstance<ToolResult>() }
    // Streaming assistant text changes the transcript but not this exact ordered list of results.
    return remember(results) { results.associateBy { it.toolCallId } }
}

internal enum class ToolPhase(val label: Int) {
    RUNNING(R.string.chat_tool_state_running),
    WAITING(R.string.chat_tool_waiting),
    NO_RESULT(R.string.chat_tool_no_result),
    INTERRUPTED(R.string.chat_interrupted),
    UNKNOWN(R.string.chat_tool_unknown),
    SUCCESS(R.string.chat_tool_state_success),
    FAILURE(R.string.chat_tool_state_failed),
}

/** UI projection only. Missing results cannot prove cancellation, failure, or a safe retry. */
internal class ChatToolActivity(
    val prompt: UserMessage?,
    val latest: ToolCall?,
    private val active: Set<String>,
    private val waiting: Set<String>,
    private val results: Map<String, ToolResult>,
) {
    fun phase(id: String): ToolPhase {
        val result = results[id]
        return when {
            result?.awaitingApproval == true -> ToolPhase.WAITING
            result?.success == true -> ToolPhase.SUCCESS
            result != null -> when (result.metadata["errorCode"]) {
                "TOOL_INTERRUPTED" -> ToolPhase.INTERRUPTED
                "TOOL_OUTCOME_UNKNOWN" -> ToolPhase.UNKNOWN
                else -> ToolPhase.FAILURE
            }
            id in waiting -> ToolPhase.WAITING
            id in active -> ToolPhase.RUNNING
            else -> ToolPhase.NO_RESULT
        }
    }
}

/**
 * Only the open turn may own a timer. A final reply (including an interruption notice) closes
 * the turn even before the next prompt is appended. Historical cards still accept late results.
 */
internal fun chatToolActivity(
    messages: List<HarnessMessage>,
    results: Map<String, ToolResult>,
    running: Boolean,
    waiting: Set<String> = emptySet(),
): ChatToolActivity {
    val active = mutableSetOf<String>()
    var latest: ToolCall? = null
    var prompt: UserMessage? = null
    if (running) {
        for (message in messages.asReversed()) {
            when (message) {
                is UserMessage -> {
                    prompt = message
                    break
                }
                is AssistantText -> if (message.totalMs != null) break
                is ToolCall -> if (message.id !in results && message.id !in waiting) {
                    active.add(message.id)
                    if (latest == null) latest = message
                }
                else -> Unit
            }
        }
    }
    return ChatToolActivity(prompt, latest, active, waiting, results)
}
