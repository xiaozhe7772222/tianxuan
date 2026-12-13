package top.wkbin.tianxuan.harness.effects

import top.wkbin.tianxuan.harness.ToolResult

/**
 * A crash is not evidence that an external operation failed. Adapted from TaiXu v1.18.0:
 * use TianXuan's existing metadata field to keep saved messages backwards compatible.
 */
internal enum class ToolRecoveryNotice(val code: String, val output: String) {
    APPROVAL_UNAVAILABLE(
        "APPROVAL_UNAVAILABLE",
        "审批已过期或已失效，未自动重放。若此前已批准，请先核验实际执行状态。",
    ),
    OUTCOME_UNKNOWN(
        "TOOL_OUTCOME_UNKNOWN",
        "工具执行期间应用进程中断，执行结果未知，可能已产生副作用。该工具不可自动重放，未再次执行。请先核验实际状态，未经确认不要重复操作。",
    ),
    STOPPED_UNKNOWN(
        "TOOL_OUTCOME_UNKNOWN",
        "用户停止了本次执行。工具结果未知，可能已产生副作用。请先核验实际状态，未经确认不要重复操作。",
    ),
    STOPPED_READ(
        "TOOL_INTERRUPTED",
        "用户停止了本次执行，只读工具已中断，未自动重放。",
    );

    fun result(id: String, createdAt: Long, callId: String) = ToolResult(
        id = id,
        createdAt = createdAt,
        toolCallId = callId,
        success = false,
        output = output,
        metadata = mapOf("errorCode" to code),
    )
}
