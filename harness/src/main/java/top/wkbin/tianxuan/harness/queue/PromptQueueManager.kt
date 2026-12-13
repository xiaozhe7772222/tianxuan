package top.wkbin.tianxuan.harness.queue

import java.util.UUID
import kotlinx.serialization.json.Json
import top.wkbin.tianxuan.core.common.logging.AppLogger
import top.wkbin.tianxuan.core.database.HarnessEntryEntity
import top.wkbin.tianxuan.core.database.HarnessQueueItemEntity
import top.wkbin.tianxuan.core.database.HarnessRuntimeRepository
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.PendingMessage
import top.wkbin.tianxuan.harness.QueuedPrompt
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.session.SessionTreeStore

enum class PromptQueue(val id: String) {
    STEER("steer"), FOLLOW_UP("follow_up"), NEXT_RUN("next_run")
}

/**
 * Durable prompt queues with explicit consumption timing.
 *
 * 所有操作以 [laneName] 定位队列（默认主 lane）；子智能体等独立 lane
 * 可通过显式传参获得同等的持久化队列能力。
 */
class PromptQueueManager(
    private val repository: HarnessRuntimeRepository,
    private val json: Json,
    private val sessionStore: SessionTreeStore,
    private val logger: AppLogger? = null,
) {
    private suspend fun decodeOrCancel(item: HarnessQueueItemEntity): PendingMessage? =
        runCatching {
            // A dynamic default can be omitted by the serializer. Use the durable enqueue
            // time, not the time the app happened to re-open or promote this row.
            json.decodeFromString(PendingMessage.serializer(), item.payloadJson).copy(createdAt = item.createdAt)
        }
            .onFailure { failure ->
                logger?.w("Removing invalid queued prompt ${item.id}: ${failure.message}")
                repository.cancelQueued(item.id)
            }.getOrNull()

    suspend fun enqueue(
        sessionId: String,
        queue: PromptQueue,
        prompt: PendingMessage,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): String = sessionStore.withLaneLock(sessionId, laneName) {
        val lane = repository.ensureLane(sessionId, laneName)
        // NEXT_RUN survives completion, cancellation of an old run and process restart.
        // Explicit user cancellation still clears the session queue.
        val operationId = if (queue == PromptQueue.NEXT_RUN) null else lane.currentOperationId
        val id = UUID.randomUUID().toString()
        repository.enqueue(
            HarnessQueueItemEntity(
                id = id,
                sessionId = sessionId,
                laneName = laneName,
                operationId = operationId,
                queueType = queue.id,
                createdAt = prompt.createdAt,
                payloadJson = json.encodeToString(PendingMessage.serializer(), prompt),
            ),
        )
        id
    }

    suspend fun list(
        sessionId: String,
        queue: PromptQueue,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): List<Pair<String, PendingMessage>> =
        repository.listQueue(sessionId, laneName, queue.id).mapNotNull { item ->
            decodeOrCancel(item)?.let { item.id to it }
        }

    suspend fun first(
        sessionId: String,
        queue: PromptQueue,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): Pair<String, PendingMessage>? = list(sessionId, queue, laneName).firstOrNull()

    suspend fun listAll(
        sessionId: String,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): List<QueuedPrompt> = repository.listAllQueues(sessionId, laneName).mapNotNull { item ->
        val queue = PromptQueue.entries.firstOrNull { it.id == item.queueType }
        if (queue == null) {
            logger?.w("Removing queued prompt ${item.id} with unknown queue type ${item.queueType}")
            repository.cancelQueued(item.id)
            return@mapNotNull null
        }
        decodeOrCancel(item)?.let { QueuedPrompt(item.id, queue, it) }
    }

    /** Edit and return the exact original row. Never apply a stale list index to a changed queue. */
    internal suspend fun editById(
        sessionId: String,
        promptId: String,
        toSteer: Boolean,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): QueuedPrompt? = sessionStore.withLaneLock(sessionId, laneName) {
        val row = repository.listAllQueues(sessionId, laneName).singleOrNull { it.id == promptId }
            ?: return@withLaneLock null
        val queue = PromptQueue.entries.firstOrNull { it.id == row.queueType } ?: return@withLaneLock null
        val pending = decodeOrCancel(row) ?: return@withLaneLock null
        val replacement = if (toSteer) {
            if (queue == PromptQueue.STEER) return@withLaneLock null
            val id = repository.findLane(sessionId, laneName)?.currentOperationId ?: return@withLaneLock null
            row.copy(
                queueType = PromptQueue.STEER.id,
                operationId = id,
                payloadJson = json.encodeToString(PendingMessage.serializer(), pending.copy(taskId = null)),
            )
        } else null
        if (!repository.editQueuedPrompt(row, replacement, pending.taskId)) return@withLaneLock null
        QueuedPrompt(row.id, queue, pending)
    }

    suspend fun cancel(sessionId: String, queue: PromptQueue, index: Int, laneName: String = SessionTreeStore.MAIN_LANE) {
        val id = list(sessionId, queue, laneName).getOrNull(index)?.first ?: return
        editById(sessionId, id, toSteer = false, laneName = laneName)
    }

    suspend fun clear(sessionId: String, queue: PromptQueue, laneName: String = SessionTreeStore.MAIN_LANE) {
        sessionStore.withLaneLock(sessionId, laneName) {
            repository.clearQueue(sessionId, laneName, queue.id)
        }
    }

    /** Atomically turns queued prompts into immutable entries on the given lane. */
    suspend fun consume(
        sessionId: String,
        queue: PromptQueue,
        limit: Int = Int.MAX_VALUE,
        laneName: String = SessionTreeStore.MAIN_LANE,
    ): List<UserMessage> = sessionStore.withLaneLock(sessionId, laneName) {
        // 与 SessionTreeStore.append 同一把 per-lane 锁：consume 会把队列项转成 lane 上的
        // message entry（读 leafId → 写 entry → 移动叶子），不持锁时与并发 append 只靠
        // DAO 的乐观校验兜底。锁内只有本地 DB 读写，无长耗时挂起。
        val items = repository.listQueue(sessionId, laneName, queue.id).take(limit)
        val consumed = ArrayList<UserMessage>(items.size)
        for (item in items) {
            val prompt = decodeOrCancel(item) ?: continue
            val lane = repository.ensureLane(sessionId, laneName)
            val message = UserMessage(
                id = UUID.randomUUID().toString(),
                createdAt = System.currentTimeMillis(),
                text = prompt.text,
                imageUrls = prompt.imageUrls,
            )
            val entry = HarnessEntryEntity(
                id = message.id,
                sessionId = sessionId,
                parentId = lane.leafId,
                createdAt = message.createdAt,
                entryType = "message",
                customType = "user",
                payloadJson = json.encodeToString(HarnessMessage.serializer(), message),
            )
            repository.consumeQueued(
                itemId = item.id,
                entry = entry,
                lane = lane.copy(leafId = entry.id, updatedAt = System.currentTimeMillis()),
            )
            consumed += message
        }
        consumed
    }
}
