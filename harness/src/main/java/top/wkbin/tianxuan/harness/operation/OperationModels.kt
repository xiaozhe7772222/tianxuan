package top.wkbin.tianxuan.harness.operation

import kotlinx.serialization.Serializable

enum class OperationKind(val id: String) {
    RUN("run"), COMPACTION("compaction"), NAVIGATION("navigation")
}

enum class OperationStatus(val id: String) {
    RUNNING("running"), WAITING_APPROVAL("waiting_approval"), SUSPENDED("suspended"), ABORTING("aborting")
}

enum class OperationPhase(val id: String) {
    CHECKPOINT("checkpoint"),
    PROVIDER_INTENT("provider_intent"),
    PROVIDER_SETTLED("provider_settled"),
    TOOL_INTENT("tool_intent"),
    TOOL_SETTLED("tool_settled"),
    WAITING_APPROVAL("waiting_approval"),
}

enum class ReplayPolicy(val id: String) {
    SAFE("safe"), NEVER("never")
}

@Serializable
data class OperationSnapshot(
    val phase: String,
    val round: Int = 0,
    val effectKind: String? = null,
    val effectId: String? = null,
    val effectPayloadJson: String? = null,
    val replayPolicy: String? = null,
    val reservedEntryId: String? = null,
    val attempt: Int = 0,
    val maxAttempts: Int = 1,
    val lastError: String? = null,
    /** Optional for compatibility with snapshots created before approval IDs were recorded. */
    val approvalRequestId: String? = null,
    val requiresReview: Boolean = false,
)

// 审批参数只在原请求中冻结；不能沿用同轮最后一个并发工具的参数或安全重放标记。
internal fun approvalSnapshot(round: Int, toolCallId: String?, requestId: String?) = OperationSnapshot(
    phase = OperationPhase.WAITING_APPROVAL.id,
    round = round,
    effectKind = "tool",
    effectId = toolCallId,
    approvalRequestId = requestId,
    replayPolicy = ReplayPolicy.NEVER.id,
)
