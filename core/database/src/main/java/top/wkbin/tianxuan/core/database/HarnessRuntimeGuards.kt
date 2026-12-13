package top.wkbin.tianxuan.core.database

/**
 * Insert entry or accept an idempotent duplicate (same session + payload).
 * A silent IGNORE against a different row must abort the
 * surrounding `@Transaction` so callers never advance `leafId` to a missing/wrong id.
 */
internal suspend fun HarnessRuntimeDao.insertEntryOrThrow(entry: HarnessEntryEntity) {
    val rowId = insertEntry(entry)
    if (rowId != -1L) return
    val existing = findEntry(entry.id)
    check(
        existing != null &&
            existing.sessionId == entry.sessionId &&
            existing.payloadJson == entry.payloadJson,
    ) {
        "Harness entry insert ignored for ${entry.id}; refusing to mutate lane/operation without a stored row"
    }
}

internal fun HarnessLaneEntity.validateAdmission(
    expected: HarnessLaneEntity,
    operation: HarnessOperationEntity,
    entry: HarnessEntryEntity?,
    queueItemId: String?,
) {
    val lane = this
    require(expected.sessionId == lane.sessionId && expected.name == lane.name)
    require(operation.id == lane.currentOperationId && operation.sessionId == lane.sessionId &&
        operation.laneName == lane.name && operation.startLeafId == expected.leafId)
    require(queueItemId == null || entry != null)
    if (entry == null) require(lane.leafId == expected.leafId)
    else require(entry.sessionId == lane.sessionId && entry.parentId == expected.leafId && entry.id == lane.leafId)
}

/** Called only inside editQueuedPrompt's Room transaction. Do not resurrect consumed or edited rows. */
internal suspend fun HarnessRuntimeDao.editPromptIfCurrent(
    expected: HarnessQueueItemEntity,
    replacement: HarnessQueueItemEntity?,
    taskId: String?,
): Boolean {
    val session = expected.sessionId
    val lane = expected.laneName
    if (expected !in listQueue(session, lane, expected.queueType)) return false
    if (replacement != null) {
        require(replacement.sessionId == session && replacement.laneName == lane && replacement.id == expected.id)
        require(replacement.queueType == "steer" && expected.queueType != "steer")
        val owner = findLane(session, lane)?.currentOperationId ?: return false
        val operation = findOperation(owner) ?: return false
        if (replacement.operationId != owner || operation.sessionId != session || operation.laneName != lane ||
            operation.status !in setOf("running", "waiting_approval")
        ) return false
    }
    if (claimQueueItem(expected.id, session, lane, expected.queueType) != 1) return false
    if (replacement != null) insertQueueItem(replacement)
    if (expected.queueType == "next_run" && taskId != null) {
        val detail = if (replacement == null) "已从等待队列移除" else "已转为本轮引导"
        cancelQueuedTask(session, taskId, detail, System.currentTimeMillis())
    }
    return true
}
