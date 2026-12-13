package top.wkbin.tianxuan.harness.compaction

import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult

/** Compute cuts over the current projection, not over the whole session tree. */
object ToolPairingBalance {
    /** Cut i is immediately before message i. A result only closes its own earlier call. */
    fun cutBalanced(messages: List<HarnessMessage>): BooleanArray {
        val balanced = BooleanArray(messages.size + 1)
        balanced[0] = true
        val pending = mutableSetOf<String>()
        for ((index, message) in messages.withIndex()) {
            when (message) {
                is ToolCall -> pending.add(message.id)
                // A wait marker is not a final outcome. A recorded failure does close the
                // exchange; keeping it paired does not retry the original operation.
                is ToolResult -> if (!message.awaitingApproval) pending.remove(message.toolCallId)
                else -> Unit
            }
            balanced[index + 1] = pending.isEmpty()
        }
        return balanced
    }

    /** Never advance past the requested anchor. Zero means there is no safe nonempty prefix. */
    fun findBalancedCut(messages: List<HarnessMessage>, preferredIndex: Int): Int {
        if (preferredIndex !in 1..messages.size) return 0
        val balanced = cutBalanced(messages)
        return (preferredIndex downTo 1).firstOrNull { balanced[it] } ?: 0
    }

    fun isBalancedAt(messages: List<HarnessMessage>, index: Int): Boolean =
        index in 0..messages.size && cutBalanced(messages)[index]
}
