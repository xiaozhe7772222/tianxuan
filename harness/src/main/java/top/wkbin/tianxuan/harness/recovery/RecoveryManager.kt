package top.wkbin.tianxuan.harness.recovery

import java.util.UUID
import kotlinx.serialization.json.Json
import top.wkbin.tianxuan.core.database.AgentApprovalRepository
import top.wkbin.tianxuan.core.database.HarnessRuntimeRepository
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.effects.ToolRecoveryNotice
import top.wkbin.tianxuan.harness.effects.ToolReplayPolicy
import top.wkbin.tianxuan.harness.events.HarnessEvent
import top.wkbin.tianxuan.harness.events.HarnessEventBus
import top.wkbin.tianxuan.harness.operation.OperationCoordinator
import top.wkbin.tianxuan.harness.operation.OperationPhase
import top.wkbin.tianxuan.harness.operation.OperationSnapshot
import top.wkbin.tianxuan.harness.operation.OperationStatus
import top.wkbin.tianxuan.harness.operation.ReplayPolicy
import top.wkbin.tianxuan.harness.session.SessionTreeStore

sealed interface RecoveryOutcome {
    data object Clean : RecoveryOutcome
    data class Suspended(
        val operationId: String,
        val reason: String,
        val historyChanged: Boolean = false,
        val requiresReview: Boolean = false,
    ) : RecoveryOutcome
    data class ToolInterrupted(val operationId: String, val toolCallId: String) : RecoveryOutcome
    data object WaitingApproval : RecoveryOutcome
}

/** Applies explicit crash policy from the last durable operation snapshot. */
class RecoveryManager(
    private val repository: HarnessRuntimeRepository,
    private val coordinator: OperationCoordinator,
    private val approvalRepository: AgentApprovalRepository? = null,
    private val json: Json,
    private val messageStore: SessionTreeStore,
    private val eventBus: HarnessEventBus,
) {
    suspend fun recoverSession(sessionId: String): RecoveryOutcome {
        val laneNames = listOf(SessionTreeStore.MAIN_LANE) +
            repository.listActiveOperations(sessionId).map { it.laneName }
                .filter { it != SessionTreeStore.MAIN_LANE }.distinct()
        var mainOutcome: RecoveryOutcome = RecoveryOutcome.Clean
        for (laneName in laneNames) {
            val outcome = recoverSessionInternal(sessionId, laneName)
            if (laneName == SessionTreeStore.MAIN_LANE) mainOutcome = outcome
            if (outcome !is RecoveryOutcome.Clean) {
                val detail = when (outcome) {
                    is RecoveryOutcome.Suspended -> outcome.reason
                    is RecoveryOutcome.ToolInterrupted -> "工具结果未知，已写入核验指引"
                    RecoveryOutcome.WaitingApproval -> "存在等待中的审批"
                    RecoveryOutcome.Clean -> null
                }
                val operationId = when (outcome) {
                    is RecoveryOutcome.Suspended -> outcome.operationId
                    is RecoveryOutcome.ToolInterrupted -> outcome.operationId
                    else -> null
                }
                eventBus.emit(
                    HarnessEvent.RecoveryApplied(
                        sessionId = sessionId,
                        timestamp = System.currentTimeMillis(),
                        operationId = operationId,
                        outcome = outcome::class.simpleName ?: "unknown",
                        detail = detail,
                    ),
                )
            }
        }
        return mainOutcome
    }

    /** Timeout reconciliation must never inspect or suspend a sibling agent's active lane. */
    internal suspend fun recoverMainLane(sessionId: String): RecoveryOutcome =
        recoverSessionInternal(sessionId, SessionTreeStore.MAIN_LANE)

    private suspend fun recoverSessionInternal(sessionId: String, laneName: String): RecoveryOutcome {
        val operation = coordinator.active(sessionId, laneName) ?: return RecoveryOutcome.Clean
        val snapshot = runCatching {
            json.decodeFromString(OperationSnapshot.serializer(), operation.stateJson)
        }.getOrNull()
        if (snapshot?.requiresReview == true) {
            return RecoveryOutcome.Suspended(operation.id, snapshot.lastError ?: "等待人工核验", requiresReview = true)
        }
        val waiting = operation.status == OperationStatus.WAITING_APPROVAL.id
        val interruptedTool = operation.status == OperationStatus.RUNNING.id &&
            (operation.phase == OperationPhase.TOOL_INTENT.id || operation.phase == OperationPhase.TOOL_SETTLED.id)
        val pending = if (waiting || interruptedTool) approvalRepository?.pendingNow(sessionId).orEmpty() else emptyList()
        if (waiting) {
            // Filtering pending rows is read-only: recovery never claims, approves or executes a request.
            if (approvalRepository == null || pending.singleOrNull { coordinator.matchesApproval(operation, it) } != null) {
                return RecoveryOutcome.WaitingApproval
            }
            val reason = "等待中的审批已过期或失效"
            val callId = operation.pendingEffectId ?: snapshot?.effectId
            val changed = if (!callId.isNullOrBlank() && messageStore.load(sessionId, laneName).unansweredCall(callId) != null) {
                recordNotice(operation.id, callId, snapshot?.round ?: 0, ToolRecoveryNotice.APPROVAL_UNAVAILABLE)
                true
            } else false
            coordinator.finish(sessionId, "aborted", details = reason, laneName = laneName, expectedOperationId = operation.id)
            return RecoveryOutcome.Suspended(operation.id, reason, historyChanged = changed, requiresReview = true)
        }
        if (snapshot == null || snapshot.phase != operation.phase) {
            coordinator.suspendOperation(operation.id, "无法解码持久化运行状态", requiresReview = true)
            return RecoveryOutcome.Suspended(operation.id, "运行状态损坏", requiresReview = true)
        }

        if (interruptedTool) {
            val history = messageStore.load(sessionId, laneName)
            // A request may have reached disk before its waiting result. Older builds could
            // also replace the wait with a sibling's TOOL_SETTLED: require a real, unanswered
            // call on this branch, not just an operation ID from a historical approval row.
            val approval = pending.singleOrNull { request ->
                val bound = request.operationId == operation.id ||
                    (request.operationId == null && request.toolCallId == operation.pendingEffectId)
                bound && request.toolCallId.isNotBlank() && history.unansweredCall(request.toolCallId) != null &&
                    history.filterIsInstance<ToolResult>().none {
                        it.toolCallId == request.toolCallId && it.approvalRequestId != null && it.approvalRequestId != request.id
                    }
            }
            if (approval != null) {
                coordinator.waitingApproval(operation.id, approval.toolCallId, approval.id)
                return RecoveryOutcome.WaitingApproval
            }
            if (snapshot.phase == OperationPhase.TOOL_INTENT.id) {
                val callId = operation.pendingEffectId ?: snapshot.effectId
                val call = callId?.let { history.unansweredCall(it) }
                if (call == null || (snapshot.effectId != null && call.id != snapshot.effectId)) {
                    val reason = "工具调用记录缺失、冲突或已有结果，请先核验实际状态"
                    coordinator.suspendOperation(operation.id, reason, requiresReview = true)
                    return RecoveryOutcome.Suspended(operation.id, reason, requiresReview = true)
                }
                // Unknown, missing or inconsistent replay policies are not evidence of safety.
                val safe = operation.replayPolicy == ReplayPolicy.SAFE.id && snapshot.replayPolicy == ReplayPolicy.SAFE.id &&
                    ToolReplayPolicy.forTool(call.tool, call.rawToolName) == ReplayPolicy.SAFE
                if (!safe) {
                    recordNotice(operation.id, call.id, snapshot.round, ToolRecoveryNotice.OUTCOME_UNKNOWN)
                    return RecoveryOutcome.ToolInterrupted(operation.id, call.id)
                }
            }
        }

        val reason = when {
            snapshot.phase == OperationPhase.TOOL_INTENT.id -> "可安全重放的工具在执行期间中断"
            snapshot.phase == OperationPhase.PROVIDER_INTENT.id -> "模型请求结果未落盘，是否产生费用无法确定"
            else -> "运行在检查点之外中断"
        }
        coordinator.suspendOperation(operation.id, reason)
        return RecoveryOutcome.Suspended(operation.id, reason)
    }

    /** A waiting placeholder does not close a call; any subsequent terminal result does. */
    private fun List<HarnessMessage>.unansweredCall(id: String): ToolCall? {
        val index = indexOfLast { it is ToolCall && it.id == id }
        if (index < 0 || subList(index + 1, size).any { it is ToolResult && it.toolCallId == id && !it.awaitingApproval }) {
            return null
        }
        return this[index] as ToolCall
    }

    private suspend fun recordNotice(operationId: String, callId: String, round: Int, notice: ToolRecoveryNotice) {
        coordinator.recordInterruption(
            operationId,
            notice.result(UUID.randomUUID().toString(), System.currentTimeMillis(), callId),
            round,
            reason = "工具结果未知，需核验实际状态后继续",
        )
    }
}
