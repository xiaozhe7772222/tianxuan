package top.wkbin.tianxuan.harness.projection

import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage

/** Counts over the supplied messages, not lifetime usage. Only paired terminal tool results count. */
object SessionStatsProjection : ProjectionDefinition<String, SessionStatsProjection.StatsState> {

    override val supportsTruncatedHistory = true
    override val key: String = "sessionStats"

    /** 当前窗口累计数字。 */
    data class StatsTotals(
        /** 不同的用户轮次数（UserMessage 数）。 */
        val turns: Int = 0,
        /** 步数（AssistantText 数）。 */
        val steps: Int = 0,
        /** 工具调用次数（ToolCall 数）。 */
        val toolCalls: Int = 0,
        /** 工具成功次数。 */
        val toolSuccesses: Int = 0,
        /** 工具失败次数。 */
        val toolFailures: Int = 0,
        /** 估算总 token（按已统计文本长度粗估）。 */
        val estimatedTokens: Int = 0,
        /** A recovery notice is not proof that the operation failed. */
        val toolUnknownOutcomes: Int = 0,
    )

    /** 折叠状态：总计 + 进行中的边界。 */
    data class StatsState(
        val totals: StatsTotals = StatsTotals(),
        /** 当前未匹配结果的 tool_call id 集合（待配对）。 */
        val pendingToolCalls: Set<String> = emptySet(),
    )

    override fun init(header: ProjectionSessionMeta, inheritedEventCount: Int): StatsState = StatsState()

    override fun apply(state: StatsState, event: HarnessMessage): StatsState {
        val totals = state.totals
        return when (event) {
            is UserMessage -> state.copy(
                totals = totals.copy(
                    turns = totals.turns + 1,
                    estimatedTokens = totals.estimatedTokens + estimateTokens(event.text),
                ),
            )
            is AssistantText -> state.copy(
                totals = totals.copy(
                    steps = totals.steps + 1,
                    estimatedTokens = totals.estimatedTokens + estimateTokens(event.text),
                ),
            )
            is ToolCall -> state.copy(
                totals = totals.copy(
                    toolCalls = totals.toolCalls + 1,
                    estimatedTokens = totals.estimatedTokens + estimateTokens(event.args.toString()),
                ),
                pendingToolCalls = state.pendingToolCalls + event.id,
            )
            is ToolResult -> {
                // A wait is not a failure. Late duplicates and orphans outside this window
                // must not close or add a second outcome for a different call.
                if (event.awaitingApproval || event.toolCallId !in state.pendingToolCalls) return state
                val unknown = event.metadata["errorCode"] == "TOOL_OUTCOME_UNKNOWN"
                state.copy(
                    totals = totals.copy(
                        toolSuccesses = totals.toolSuccesses + if (!unknown && event.success) 1 else 0,
                        toolFailures = totals.toolFailures + if (!unknown && !event.success) 1 else 0,
                        toolUnknownOutcomes = totals.toolUnknownOutcomes + if (unknown) 1 else 0,
                        estimatedTokens = totals.estimatedTokens + estimateTokens(event.output),
                    ),
                    pendingToolCalls = state.pendingToolCalls - event.toolCallId,
                )
            }
            else -> state // 不关心的消息类型：返回同一引用
        }
    }

    override fun view(state: StatsState): Any? = state.totals

    private fun estimateTokens(text: String): Int = text.length / 4
}
