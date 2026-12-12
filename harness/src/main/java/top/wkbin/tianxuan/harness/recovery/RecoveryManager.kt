package top.wkbin.tianxuan.harness.recovery

import java.util.UUID
import kotlinx.serialization.json.Json
import top.wkbin.tianxuan.core.database.AgentApprovalRepository
import top.wkbin.tianxuan.core.database.HarnessRuntimeRepository
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.events.HarnessEvent
import top.wkbin.tianxuan.harness.events.HarnessEventBus
import top.wkbin.tianxuan.harness.operation.OperationCoordinator
import top.wkbin.tianxuan.harness.operation.OperationPhase
import top.wkbin.tianxuan.harness.operation.OperationSnapshot
import top.wkbin.tianxuan.harness.operation.OperationStatus
import top.wkbin.tianxuan.harness.operation.ReplayPolicy
import top.wkbin.tianxuan.harness.session.SessionTreeStore

/**
 * 会话崩溃恢复（对齐 DSH session/src/repair.ts）。
 *
 * 在 recoverSession 中，对崩溃时最后一条消息为 AssistantText/ToolCall 的会话
 * 合成 TurnEndReason.Interrupted 标记——通过 SessionRepair.needsInterruptedMarker 判定。
 */
sealed interface RecoveryOutcome {
    data object Clean : RecoveryOutcome
    data class Suspended(val operationId: String, val reason: String) : RecoveryOutcome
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
        // 会话崩溃恢复（对齐 DSH session/src/repair.ts）：
        // 检查会话最后一条消息是否表示该轮未正常结束，
        // 如果需要则合成 TurnEndReason.Interrupted 标记。
        // 标记是追认的——不改变已写入的消息，只给崩溃场景一个明确的结束归因。
        runCatching {
            val lastMessage = messageStore?.load(sessionId)?.lastOrNull()
            top.wkbin.tianxuan.harness.session.SessionRepair.synthesizeInterruptedReason(sessionId, lastMessage)
        }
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
                    is RecoveryOutcome.ToolInterrupted -> "不可重放工具已写入中断结果"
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

    private suspend fun recoverSessionInternal(sessionId: String, laneName: String): RecoveryOutcome {
        // 不回退到遗留的活动行：只有当前 lane 指向的操作才有资格恢复。
        val currentId = repository.findLane(sessionId, laneName)?.currentOperationId ?: return RecoveryOutcome.Clean
        val operation = repository.findOperation(currentId)
            ?.takeIf { it.sessionId == sessionId && it.laneName == laneName } ?: return RecoveryOutcome.Clean
        val waiting = operation.status == OperationStatus.WAITING_APPROVAL.id
        val interruptedTool = operation.status == OperationStatus.RUNNING.id &&
            (operation.phase == OperationPhase.TOOL_INTENT.id || operation.phase == OperationPhase.TOOL_SETTLED.id)
        // pendingNow 仅过滤过期记录，不领取、续期或执行请求。旧版无 operationId 时只接受精确的调用 ID。
        val pending = if (waiting || interruptedTool) approvalRepository?.pendingNow(sessionId).orEmpty() else emptyList()
        val approval = pending.firstOrNull { it.operationId == operation.id }
            ?: pending.firstOrNull {
                it.operationId == null && it.toolCallId.isNotBlank() && it.toolCallId == operation.pendingEffectId
            }
        if (waiting) {
            if (approvalRepository == null || approval != null) return RecoveryOutcome.WaitingApproval
            val reason = "等待中的审批已过期或失效"
            coordinator.finish(sessionId, "aborted", details = reason, laneName = laneName, expectedOperationId = operation.id)
            return RecoveryOutcome.Suspended(operation.id, reason)
        }
        val snapshot = runCatching {
            json.decodeFromString(OperationSnapshot.serializer(), operation.stateJson)
        }.getOrElse {
            coordinator.suspendOperation(operation.id, "无法解码持久化运行状态")
            return RecoveryOutcome.Suspended(operation.id, "运行状态损坏")
        }

        // 请求先于工具结果落库；也兼容旧版把等待状态误写回 TOOL_SETTLED 的快照。
        if (approval != null) {
            coordinator.waitingApproval(operation.id, approval.toolCallId)
            return RecoveryOutcome.WaitingApproval
        }

        if (snapshot.phase == OperationPhase.TOOL_INTENT.id && operation.replayPolicy == ReplayPolicy.NEVER.id) {
            val toolCallId = snapshot.effectId ?: operation.pendingEffectId ?: "unknown"
            coordinator.toolSettled(
                operationId = operation.id,
                message = ToolResult(
                    id = UUID.randomUUID().toString(),
                    createdAt = System.currentTimeMillis(),
                    toolCallId = toolCallId,
                    success = false,
                    output = "工具执行期间应用进程中断。该工具声明为不可安全重放，因此未再次执行。",
                ),
                round = snapshot.round,
            )
            coordinator.suspendOperation(operation.id, "不可重放工具已写入中断结果，等待恢复运行")
            return RecoveryOutcome.ToolInterrupted(operation.id, toolCallId)
        }

        val reason = when {
            snapshot.phase == OperationPhase.TOOL_INTENT.id -> "可安全重放的工具在执行期间中断"
            snapshot.phase == OperationPhase.PROVIDER_INTENT.id -> "模型请求结果未落盘，是否产生费用无法确定"
            else -> "运行在检查点之外中断"
        }
        coordinator.suspendOperation(operation.id, reason)
        return RecoveryOutcome.Suspended(operation.id, reason)
    }
}
