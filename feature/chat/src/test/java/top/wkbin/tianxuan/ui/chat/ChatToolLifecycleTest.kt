// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import kotlinx.serialization.json.buildJsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage

class ChatToolLifecycleTest {
    private val prompt = UserMessage("u", 1L, "Draft")
    private val a = ToolCall("a", 2L, HarnessTool.READ, buildJsonObject {})
    private val b = a.copy(id = "b", createdAt = 3L)
    private val c = a.copy(id = "c", createdAt = 4L)
    private val result = ToolResult("r", 5L, b.id, true, "ok")

    @Test fun liveParallelCallsAreIndependentOfWaitingAndSettledCalls() {
        val activity = chatToolActivity(listOf(prompt, a, b, c), mapOf("b" to result), true, setOf("c"))
        assertEquals(prompt, activity.prompt)
        assertEquals(a, activity.latest)
        assertEquals(ToolPhase.RUNNING, activity.phase("a"))
        assertEquals(ToolPhase.SUCCESS, activity.phase("b"))
        assertEquals(ToolPhase.WAITING, activity.phase("c"))
    }

    @Test fun stoppedTurnsHaveNoActiveTimersAndNoInventedOutcome() {
        val activity = chatToolActivity(listOf(prompt, a, b, c), mapOf("b" to result), false, setOf("a"))
        assertNull(activity.latest)
        assertEquals(ToolPhase.WAITING, activity.phase("a"))
        assertEquals(ToolPhase.SUCCESS, activity.phase("b"))
        assertEquals(ToolPhase.NO_RESULT, activity.phase("c"))
    }

    @Test fun latestPromptBoundsTheOpenTurnWithoutUsingWallClockOrder() {
        val next = UserMessage("v", 0L, "Next")
        val activity = chatToolActivity(listOf(prompt, a, next, b, c), emptyMap(), true)
        assertEquals(next, activity.prompt)
        assertEquals(c, activity.latest)
        assertEquals(ToolPhase.NO_RESULT, activity.phase("a"))
        assertEquals(ToolPhase.RUNNING, activity.phase("b"))
        assertEquals(ToolPhase.RUNNING, activity.phase("c"))
    }

    @Test fun aTerminalReplyBoundsActivityBeforeTheNextPromptArrives() {
        val interim = AssistantText("response", 4L, "Response")
        assertEquals(a, chatToolActivity(listOf(prompt, a, interim), emptyMap(), true).latest)
        val ended = chatToolActivity(listOf(prompt, a, interim.copy(totalMs = 0L)), emptyMap(), true)
        assertNull(ended.latest)
        assertNull(ended.prompt)
        assertEquals(ToolPhase.NO_RESULT, ended.phase("a"))
    }

    @Test fun persistedRecoveryCodesDoNotBecomeGenericFailures() {
        fun phase(code: String?, waiting: Boolean = false) = chatToolActivity(
            listOf(prompt, b),
            mapOf("b" to result.copy(success = false, awaitingApproval = waiting, metadata = mapOf("errorCode" to code.orEmpty()))),
            running = false,
        ).phase("b")
        assertEquals(ToolPhase.INTERRUPTED, phase("TOOL_INTERRUPTED"))
        assertEquals(ToolPhase.UNKNOWN, phase("TOOL_OUTCOME_UNKNOWN"))
        assertEquals(ToolPhase.FAILURE, phase("OTHER"))
        assertEquals(ToolPhase.WAITING, phase(null, waiting = true))
    }

    @Test fun aLateResultOverridesAnObsoleteWaitingFlag() {
        val activity = chatToolActivity(listOf(prompt, b), mapOf("b" to result), false, setOf("b"))
        assertEquals(ToolPhase.SUCCESS, activity.phase("b"))
        assertNull(activity.latest)
    }
}
