package top.wkbin.tianxuan.harness.effects

import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.operation.ReplayPolicy

/**
 * 为所有尚无 [ToolResult] 的悬空 [ToolCall] 生成修复计划（策略与执行分离，
 * 便于单元测试）：
 *
 * - 用户主动停止（interrupted=true）：一律写中断占位，绝不重放。
 * - 新运行开始时的历史修复（interrupted=false；能走到这里的悬空调用只可能来自
 *   进程死亡残留——用户取消的运行在取消处理器里已用 interrupted=true 修复）：
 *   SAFE 工具（read / history 查询类只读操作）计划为重放执行，无缝续接上一轮；
 *   NEVER 工具（写操作 / 外部副作用）写入结果未知提示，要求先核验实际状态——
 *   防止崩溃前的写操作在未经用户确认的情况下被再次执行。
 */
object DanglingToolCallPlanner {

    sealed interface RepairAction {
        val call: ToolCall
    }

    /** 可自动重放的 SAFE 只读工具（仅进程死亡残留场景），由外层负责执行与落盘。 */
    data class Replay(override val call: ToolCall) : RepairAction

    /** 写占位结果说明原因，不再次执行。 */
    class Stubbed internal constructor(override val call: ToolCall, internal val notice: ToolRecoveryNotice) : RepairAction {
        val note: String get() = notice.output
    }

    fun plan(messages: List<HarnessMessage>, interrupted: Boolean): List<RepairAction> {
        val answeredIds = messages.filterIsInstance<ToolResult>().mapTo(mutableSetOf()) { it.toolCallId }
        return messages.filterIsInstance<ToolCall>()
            .filter { it.id !in answeredIds }
            .distinctBy { it.id }
            .map { call ->
                val safe = ToolReplayPolicy.forTool(call.tool, call.rawToolName) == ReplayPolicy.SAFE
                when {
                    safe && !interrupted -> Replay(call)
                    safe -> Stubbed(call, ToolRecoveryNotice.STOPPED_READ)
                    interrupted -> Stubbed(call, ToolRecoveryNotice.STOPPED_UNKNOWN)
                    else -> Stubbed(call, ToolRecoveryNotice.OUTCOME_UNKNOWN)
                }
            }
    }
}
