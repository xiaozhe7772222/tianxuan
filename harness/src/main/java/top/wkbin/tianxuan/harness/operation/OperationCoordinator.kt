package top.wkbin.tianxuan.harness.operation

import java.util.UUID
import kotlinx.serialization.json.Json
import top.wkbin.tianxuan.core.database.AgentApprovalRequestEntity
import top.wkbin.tianxuan.core.database.HarnessEntryEntity
import top.wkbin.tianxuan.core.database.HarnessLaneEntity
import top.wkbin.tianxuan.core.database.HarnessLaneResultEntity
import top.wkbin.tianxuan.core.database.HarnessOperationEntity
import top.wkbin.tianxuan.core.database.HarnessRuntimeRepository
import top.wkbin.tianxuan.core.database.HarnessUsageEntity
import top.wkbin.tianxuan.harness.ChatUsage
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.events.HarnessEvent
import top.wkbin.tianxuan.harness.events.HarnessEventBus
import top.wkbin.tianxuan.harness.session.SessionLaneLocks.withRetainedLaneLock
import top.wkbin.tianxuan.harness.session.SessionTreeStore

/** Owns all durable operation transitions and their transaction boundaries. */
class OperationCoordinator(
    private val repository: HarnessRuntimeRepository,
    private val json: Json,
    private val eventBus: HarnessEventBus,
) {
    suspend fun acceptRun(
        sessionId: String,
        userMessage: HarnessMessage,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): String = withRetainedLaneLock(sessionId, laneName) {
        acceptInput(sessionId, laneName, userMessage)
    }

    suspend fun acceptQueuedRun(sessionId: String, queueItemId: String, userMessage: HarnessMessage): String =
        withRetainedLaneLock(sessionId, SessionTreeStore.MAIN_LANE) {
            acceptInput(sessionId, SessionTreeStore.MAIN_LANE, userMessage, queueItemId)
        }

    suspend fun beginRun(
        sessionId: String,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): String = withRetainedLaneLock(sessionId, laneName) {
        acceptInput(sessionId, laneName, userMessage = null)
    }

    /** Caller owns the journal lock; beginRun without input can reuse an existing live operation. */
    private suspend fun acceptInput(
        sessionId: String,
        laneName: String,
        userMessage: HarnessMessage?,
        queueItemId: String? = null,
    ): String {
        val lane = repository.ensureLane(sessionId, laneName)
        val previous = ownedOperation(lane)
        if (userMessage == null && previous != null && previous.status != OperationStatus.SUSPENDED.id) {
            return previous.id
        }
        val now = System.currentTimeMillis()
        val operationId = UUID.randomUUID().toString()
        val entry = userMessage?.let { messageEntry(sessionId, lane.leafId, it) }
        val operation = newOperation(operationId, sessionId, lane, now)
        val nextLane = lane.copy(
            leafId = entry?.id ?: lane.leafId,
            currentOperationId = operationId,
            updatedAt = now,
            faulted = false,
        )
        val result = previous?.let {
            HarnessLaneResultEntity(
                sessionId, laneName, it.id, "aborted", null,
                "上次运行未完成（进程中断或审批等待失效），已被新请求接管", now,
            )
        }
        repository.takeOverRun(lane, result, nextLane, operation, entry, queueItemId)
        if (result != null) {
            eventBus.emit(HarnessEvent.OperationFinished(sessionId, now, result.operationId, laneName, result.outcome, result.detailsJson))
        }
        eventBus.emit(HarnessEvent.OperationStarted(sessionId, now, operationId, laneName))
        return operationId
    }

    suspend fun providerIntent(operationId: String, effectId: String, round: Int, attempt: Int, maxAttempts: Int) {
        transition(
            operationId,
            OperationStatus.RUNNING,
            OperationSnapshot(
                phase = OperationPhase.PROVIDER_INTENT.id,
                round = round,
                effectKind = "provider",
                effectId = effectId,
                reservedEntryId = effectId,
                attempt = attempt,
                maxAttempts = maxAttempts,
            ),
            ReplayPolicy.NEVER,
        )
        emitFor(operationId) { sessionId, timestamp, _ ->
            HarnessEvent.ProviderRoundStarted(sessionId, timestamp, operationId, round, attempt)
        }
    }

    suspend fun providerSettled(operationId: String, message: HarnessMessage?, usage: HarnessUsageEntity? = null, round: Int) {
        settle(
            operationId = operationId,
            message = message,
            usage = usage,
            snapshot = OperationSnapshot(phase = OperationPhase.PROVIDER_SETTLED.id, round = round),
        )
        emitFor(operationId) { sessionId, timestamp, _ ->
            HarnessEvent.ProviderRoundSettled(
                sessionId, timestamp, operationId, round,
                entryId = message?.id,
                inputTokens = usage?.inputTokens ?: 0,
                outputTokens = usage?.outputTokens ?: 0,
            )
        }
    }

    suspend fun toolIntent(operationId: String, message: HarnessMessage, payloadJson: String, replay: ReplayPolicy, round: Int) {
        val snapshot = OperationSnapshot(
            phase = OperationPhase.TOOL_INTENT.id,
            round = round,
            effectKind = "tool",
            effectId = message.id,
            effectPayloadJson = payloadJson,
            replayPolicy = replay.id,
        )
        settle(operationId, message, null, snapshot, replay)
        emitFor(operationId) { sessionId, timestamp, _ ->
            val toolCall = message as? top.wkbin.tianxuan.harness.ToolCall
            HarnessEvent.ToolCallStarted(
                sessionId, timestamp, operationId,
                toolCallId = message.id,
                toolName = toolCall?.rawToolName ?: "tool",
            )
        }
    }

    suspend fun toolSettled(operationId: String, message: HarnessMessage, round: Int, toolName: String? = null) {
        val result = message as? ToolResult
        val waiting = result?.takeIf { it.awaitingApproval }
        settle(
            operationId = operationId,
            message = message,
            usage = null,
            snapshot = if (waiting != null) approvalSnapshot(round, waiting.toolCallId, waiting.approvalRequestId)
                else OperationSnapshot(phase = OperationPhase.TOOL_SETTLED.id, round = round),
            replay = if (waiting != null) ReplayPolicy.NEVER else null,
        )
        emitFor(operationId) { sessionId, timestamp, _ ->
            HarnessEvent.ToolCallSettled(
                sessionId, timestamp, operationId,
                toolCallId = result?.toolCallId ?: message.id,
                toolName = toolName ?: "tool",
                success = result?.success ?: true,
                durationMs = result?.durationMs,
            )
        }
    }

    /** Keep the no-replay checkpoint and terminal notice in a single transaction across restarts. */
    internal suspend fun recordInterruption(operationId: String, message: ToolResult, round: Int, reason: String) {
        settle(
            operationId, message, null,
            OperationSnapshot(
                phase = OperationPhase.TOOL_SETTLED.id, round = round, lastError = reason, requiresReview = true,
            ),
            ReplayPolicy.NEVER,
        )
    }

    // 审批参数只在原请求中冻结；不能沿用同轮最后一个并发工具的参数或安全重放标记。
    private fun approvalSnapshot(round: Int, toolCallId: String?, requestId: String?) = OperationSnapshot(
        phase = OperationPhase.WAITING_APPROVAL.id,
        round = round,
        effectKind = "tool",
        effectId = toolCallId,
        approvalRequestId = requestId,
        replayPolicy = ReplayPolicy.NEVER.id,
    )

    /** Reconciles a pending request written before its result was committed (including older builds). */
    suspend fun waitingApproval(operationId: String, toolCallId: String? = null, requestId: String? = null) {
        withCurrentOwner(operationId) { current, _ ->
            val previous = decode(current)
            val snapshot = approvalSnapshot(previous.round, toolCallId ?: previous.effectId.takeIf { previous.effectKind == "tool" }, requestId)
            saveTransition(current, OperationStatus.WAITING_APPROVAL, snapshot, ReplayPolicy.NEVER)
        }
    }

    /** Persist a non-replayable execution boundary without adding a duplicate ToolCall to history. */
    internal suspend fun recordApprovedExecution(operationId: String, callId: String, requestId: String) {
        withCurrentOwner(operationId) { current, _ ->
            val waiting = decode(current)
            check(current.status == OperationStatus.WAITING_APPROVAL.id &&
                current.phase == OperationPhase.WAITING_APPROVAL.id && current.pendingEffectId == callId &&
                waiting.phase == current.phase && waiting.effectId == callId &&
                (waiting.approvalRequestId == null || waiting.approvalRequestId == requestId)) {
                "Approval no longer belongs to this operation"
            }
            saveTransition(
                current, OperationStatus.RUNNING,
                OperationSnapshot(
                    phase = OperationPhase.TOOL_INTENT.id, round = waiting.round,
                    effectKind = "tool", effectId = callId, replayPolicy = ReplayPolicy.NEVER.id,
                ),
                ReplayPolicy.NEVER,
            )
        }
    }

    suspend fun suspendOperation(operationId: String, reason: String, requiresReview: Boolean = false) {
        withCurrentOwner(operationId) { current, _ ->
            // 半截 JSON 只能降级保存为最小快照，保留故障原因，不能当作可重放的授权。
            val snapshot = runCatching { decode(current) }
                .getOrElse { OperationSnapshot(phase = current.phase) }
                .let { it.copy(lastError = reason, requiresReview = requiresReview || it.requiresReview) }
            saveTransition(current, OperationStatus.SUSPENDED, snapshot, current.replayPolicy?.let(::replayPolicy))
        }
    }

    suspend fun finish(
        sessionId: String,
        outcome: String,
        finalEntryId: String? = null,
        details: String? = null,
        laneName: String = SessionTreeStore.MAIN_LANE,
        expectedOperationId: String? = null,
    ) = withRetainedLaneLock(sessionId, laneName) {
        val lane = repository.findLane(sessionId, laneName) ?: return@withRetainedLaneLock
        val operationId = ownedOperation(lane)?.id ?: return@withRetainedLaneLock
        if (expectedOperationId != null && operationId != expectedOperationId) return@withRetainedLaneLock
        val now = System.currentTimeMillis()
        // faulted 必须在这里落盘：LaneManager.branches() 用它给子智能体 lane 的圆点着色
        // （红=中断 / 绿=正常），而此前全仓库没有写入点，字段恒为 false，于是"批次汇总判失败、
        // 每个子任务圆点却全是绿色"。每次收尾都按本轮结果整体覆盖，成功即自动清除上一轮的标记。
        // 只把 "failed" 视为中断："aborted" 同时被用户主动停止与进程中断复用，
        // 计入会把"用户点了停止"的主线也标成故障。
        repository.finishOperation(
            HarnessLaneResultEntity(sessionId, lane.name, operationId, outcome, finalEntryId, details, now),
            lane.copy(currentOperationId = null, updatedAt = now, faulted = outcome == "failed"),
        )
        eventBus.emit(HarnessEvent.OperationFinished(sessionId, now, operationId, laneName, outcome, details))
    }

    /** A historical operation row is never by itself authority to resume a lane. */
    suspend fun active(sessionId: String, laneName: String = SessionTreeStore.MAIN_LANE): HarnessOperationEntity? =
        repository.findLane(sessionId, laneName)?.let { ownedOperation(it) }

    private suspend fun ownedOperation(lane: HarnessLaneEntity): HarnessOperationEntity? =
        lane.currentOperationId?.let { repository.findOperation(it) }
            ?.takeIf { it.sessionId == lane.sessionId && it.laneName == lane.name }

    suspend fun operationExists(operationId: String): Boolean = repository.findOperation(operationId) != null

    internal fun matchesApproval(
        operation: HarnessOperationEntity?,
        request: AgentApprovalRequestEntity,
    ): Boolean {
        operation ?: return false
        if (operation.status != OperationStatus.WAITING_APPROVAL.id ||
            operation.phase != OperationPhase.WAITING_APPROVAL.id ||
            operation.sessionId != request.sessionId || request.toolCallId.isBlank() ||
            (request.operationId != null && operation.id != request.operationId) ||
            operation.pendingEffectId != request.toolCallId
        ) return false
        val snapshot = runCatching { decode(operation) }.getOrNull() ?: return false
        return snapshot.phase == operation.phase && snapshot.effectId == request.toolCallId &&
            (snapshot.approvalRequestId == null || snapshot.approvalRequestId == request.id)
    }

    /** Resolve routing before locking, then re-read the authoritative row inside the lock. */
    private suspend fun withCurrentOwner(
        operationId: String,
        block: suspend (HarnessOperationEntity, HarnessLaneEntity) -> Unit,
    ) {
        val original = requireOperation(operationId)
        withRetainedLaneLock(original.sessionId, original.laneName) {
            val lane = repository.findLane(original.sessionId, original.laneName) ?: error("Missing operation lane")
            val current = ownedOperation(lane)
            check(current != null && current.id == operationId) { "Operation no longer owns this lane" }
            block(current, lane)
        }
    }

    /** Builds an append-only ledger row from provider-reported usage. */
    fun usageEntity(
        sessionId: String,
        operationId: String,
        entryId: String?,
        provider: String?,
        modelId: String?,
        usage: ChatUsage,
    ): HarnessUsageEntity = HarnessUsageEntity(
        id = UUID.randomUUID().toString(),
        sessionId = sessionId,
        operationId = operationId,
        entryId = entryId,
        provider = provider,
        modelId = modelId,
        inputTokens = usage.inputTokens,
        outputTokens = usage.outputTokens,
        reasoningTokens = usage.reasoningTokens,
        cacheReadTokens = usage.cacheReadTokens,
        cacheWriteTokens = usage.cacheWriteTokens,
        createdAt = System.currentTimeMillis(),
    )

    private suspend fun settle(
        operationId: String,
        message: HarnessMessage?,
        usage: HarnessUsageEntity?,
        snapshot: OperationSnapshot,
        replay: ReplayPolicy? = null,
    ) = withCurrentOwner(operationId) { current, lane ->
        val entry = message?.let { messageEntry(current.sessionId, lane.leafId, it) }
        val now = System.currentTimeMillis()
        // Late results for sibling calls never clear the wait; the actual answer closes it
        // in the same commit so a restart cannot report an already-answered request as expired.
        val keepWaiting = current.status == OperationStatus.WAITING_APPROVAL.id &&
            snapshot.phase == OperationPhase.TOOL_SETTLED.id &&
            (message !is ToolResult || message.toolCallId != current.pendingEffectId)
        val next = if (keepWaiting) current.copy(updatedAt = now) else current.copy(
            status = when {
                snapshot.requiresReview -> OperationStatus.SUSPENDED.id
                snapshot.phase == OperationPhase.WAITING_APPROVAL.id -> OperationStatus.WAITING_APPROVAL.id
                else -> OperationStatus.RUNNING.id
            },
            phase = snapshot.phase,
            updatedAt = now,
            stateJson = json.encodeToString(OperationSnapshot.serializer(), snapshot),
            pendingEffectKind = snapshot.effectKind,
            pendingEffectId = snapshot.effectId,
            replayPolicy = replay?.id,
            attempt = snapshot.attempt,
        )
        repository.settleEffect(entry, usage, next, lane.copy(leafId = entry?.id ?: lane.leafId, updatedAt = now))
    }

    private suspend fun transition(operationId: String, status: OperationStatus, snapshot: OperationSnapshot, replay: ReplayPolicy?) =
        withCurrentOwner(operationId) { current, _ -> saveTransition(current, status, snapshot, replay) }

    private suspend fun saveTransition(
        current: HarnessOperationEntity,
        status: OperationStatus,
        snapshot: OperationSnapshot,
        replay: ReplayPolicy?,
    ) {
        repository.saveOperation(
            current.copy(
                status = status.id,
                phase = snapshot.phase,
                updatedAt = System.currentTimeMillis(),
                stateJson = json.encodeToString(OperationSnapshot.serializer(), snapshot),
                pendingEffectKind = snapshot.effectKind,
                pendingEffectId = snapshot.effectId,
                replayPolicy = replay?.id,
                attempt = snapshot.attempt,
            ),
        )
    }

    private suspend fun requireOperation(operationId: String) =
        repository.findOperation(operationId) ?: error("Missing harness operation $operationId")

    /** 从 operation 行补齐事件路由键；operation 已被清理时静默跳过（事件尽力投递）。 */
    private suspend fun emitFor(operationId: String, build: (sessionId: String, timestamp: Long, laneName: String) -> HarnessEvent) {
        val operation = repository.findOperation(operationId) ?: return
        eventBus.emit(build(operation.sessionId, System.currentTimeMillis(), operation.laneName))
    }

    private fun newOperation(id: String, sessionId: String, lane: HarnessLaneEntity, now: Long): HarnessOperationEntity {
        val snapshot = OperationSnapshot(phase = OperationPhase.CHECKPOINT.id)
        return HarnessOperationEntity(
            id = id,
            sessionId = sessionId,
            laneName = lane.name,
            kind = OperationKind.RUN.id,
            status = OperationStatus.RUNNING.id,
            phase = snapshot.phase,
            startedAt = now,
            updatedAt = now,
            startLeafId = lane.leafId,
            stateJson = json.encodeToString(OperationSnapshot.serializer(), snapshot),
        )
    }

    private fun messageEntry(sessionId: String, parentId: String?, message: HarnessMessage) = HarnessEntryEntity(
        id = message.id,
        sessionId = sessionId,
        parentId = parentId,
        createdAt = message.createdAt,
        entryType = "message",
        customType = message.serialType(),
        payloadJson = json.encodeToString(HarnessMessage.serializer(), message),
    )

    private fun decode(operation: HarnessOperationEntity): OperationSnapshot =
        json.decodeFromString(OperationSnapshot.serializer(), operation.stateJson)

    private fun replayPolicy(id: String): ReplayPolicy = ReplayPolicy.entries.firstOrNull { it.id == id } ?: ReplayPolicy.NEVER
}

private fun HarnessMessage.serialType(): String = when (this) {
    is top.wkbin.tianxuan.harness.UserMessage -> "user"
    is top.wkbin.tianxuan.harness.AssistantText -> "assistant"
    is top.wkbin.tianxuan.harness.ToolCall -> "tool_call"
    is top.wkbin.tianxuan.harness.ToolResult -> "tool_result"
    is top.wkbin.tianxuan.harness.CapabilityEvent -> "capability_event"
    is top.wkbin.tianxuan.harness.SkillSuggestion -> "skill_suggestion"
    is top.wkbin.tianxuan.harness.ModelSwitchEvent -> "model_switch"
}
