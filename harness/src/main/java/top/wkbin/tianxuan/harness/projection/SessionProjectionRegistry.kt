package top.wkbin.tianxuan.harness.projection

import kotlinx.serialization.json.Json
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.session.SessionTreeStore

/**
 * 投影初始化的不可变会话元数据（对齐 DSH SessionHeader 的最小投影面）。
 * 单元只读此快照，不依赖数据库实体——投影保持纯折叠（驱动逻辑与存储解耦）。
 */
data class ProjectionSessionMeta(
    /** 会话 ID。 */
    val id: String,
    /** Unix epoch 毫秒，会话创建时间。 */
    val createdAt: Long,
    /** 会话绝对工作目录（若有）。 */
    val cwd: String? = null,
    /** 分叉来源会话 ID（若有）。 */
    val parentSessionId: String? = null,
    /** 是否包含分叉继承的事件前缀。 */
    val isSeeded: Boolean = false,
    /** 会话起源分类（subagent 等）。 */
    val origin: String? = null,
    /** 委派深度。 */
    val delegationDepth: Int? = null,
)

/**
 * 状态驱动纯折叠单元（对齐 DSH session-projection/src/index.ts 的 ProjectionDefinition）。
 *
 * 框架在每个已提交的会话事件上驱动 [apply]；域仅持有计算逻辑，不持有订阅。
 * 所有函数必须是同步的（异步单元会撕裂载体的一致性切面）。
 *
 * @param K 投影键类型
 * @param S 状态类型
 */
interface ProjectionDefinition<K : Any, S> {
    /** 此单元拥有的投影键。 */
    val key: K

    /** Only window-relative units may fold without their prefix; a plan mode could predate the window. */
    val supportsTruncatedHistory: Boolean get() = false

    /** 空日志及不可变会话元数据的初始状态。 */
    fun init(header: ProjectionSessionMeta, inheritedEventCount: Int): S

    /**
     * 纯转换：先前状态 + 一个已提交事件 → 下一状态。
     * 对不关心的事件必须返回同一状态引用（=== 产生零下游工作）。
     *
     * @param state 覆盖所有先前事件的状态
     * @param event 下一个已提交的会话事件
     * @return 下一状态（事件不属于此单元时为同一引用）
     */
    fun apply(state: S, event: HarnessMessage): S

    /**
     * 客户端视图（host-only 单元可省略）。
     * 不可变视图按值比较，重复快照不重复发布。
     */
    fun view(state: S): Any?
}

/**
 * 变更监听器：仅发布当前窗口内变更的视图。
 * [value] 是视图值，前缀不完整而无法继续提供该视图时为 null；[seq] 是快照的分支末端序列号或独立增量流的逻辑序号。
 */
typealias ProjectionChangeListener = (value: Any?, seq: Long) -> Unit

/**
 * 会话投影注册表（对齐 DSH session-projection/src/index.ts 的 SessionProjectionRegistry）。
 *
 * 汇聚注册的投影单元、按会话驱动它们、向消费者暴露最新状态快照。
 * 每个投影单元是独立的纯折叠，注册表只负责订阅、每会话水位线缓存和变更通知。
 *
 * @param json JSON 序列化器（用于状态持久化缓存）
 */
class SessionProjectionRegistry(
    private val json: Json,
) {
    private data class Frame(
        val states: Map<String, Any> = emptyMap(),
        val through: Long = -1L,
        val snapshot: Boolean = false,
    )

    private class SessionProjections {
        @Volatile var frame = Frame()
        // Per-key stamps let an unchanged reentrant refresh finish notifying other listeners.
        val lastChange = mutableMapOf<String, Any>()
        val listeners = java.util.concurrent.ConcurrentHashMap<String, java.util.concurrent.CopyOnWriteArrayList<ProjectionChangeListener>>()
    }

    private val definitions = java.util.concurrent.ConcurrentHashMap<String, ProjectionDefinition<*, *>>()
    private val sessions = java.util.concurrent.ConcurrentHashMap<String, SessionProjections>()

    /**
     * 注册一个投影单元。
     */
    fun register(definition: ProjectionDefinition<*, *>) {
        val key = definition.key.toString()
        require(definitions.putIfAbsent(key, definition) == null) { "Projection key \"$key\" already registered" }
    }

    /** Delta only. The caller supplies each new message once, in order, on an unchanged branch.
     * Standalone delta streams count positions from zero; they are not database sequence numbers. */
    fun drive(sessionId: String, header: ProjectionSessionMeta, events: List<HarnessMessage>) {
        require(sessionId == header.id)
        if (events.isNotEmpty()) publish(header, events, null)
    }

    /** Replace the bounded branch window in full, even after rewinds, truncation or equal-length forks.
     * The Room watermark may decrease. Never infer an unseen prefix from a count or timestamp. */
    internal fun replaceSnapshot(header: ProjectionSessionMeta, window: SessionTreeStore.ProjectionWindow) {
        publish(header, window.messages, window.throughSequence, window.truncated)
    }

    @Suppress("UNCHECKED_CAST")
    private fun publish(
        header: ProjectionSessionMeta,
        events: List<HarnessMessage>,
        through: Long?,
        truncated: Boolean = false,
    ) {
        val projections = sessions.computeIfAbsent(header.id) { SessionProjections() }
        val changed = mutableMapOf<String, Any?>()
        val stamp = Any()
        val frame = synchronized(projections) {
            val previous = projections.frame
            check(through != null || !previous.snapshot) { "Cannot append a delta to a Room snapshot" }
            val next = mutableMapOf<String, Any>()
            for ((key, definition) in definitions) {
                val unit = definition as ProjectionDefinition<Any, Any>
                val old = previous.states[key]
                if (truncated && !unit.supportsTruncatedHistory) {
                    if (old != null && unit.view(old) != null) changed[key] = null
                    continue
                }
                val initial = if (through == null && old != null) old else unit.init(header, 0)
                val state = events.fold(initial, unit::apply)
                next[key] = state
                val view = unit.view(state)
                if (view != null && (old == null || unit.view(old) != view)) changed[key] = view
            }
            // Commit all units together; no partial update if a fold fails.
            changed.keys.forEach { projections.lastChange[it] = stamp }
            Frame(next, through ?: (previous.through + events.size), through != null).also { projections.frame = it }
        }
        // A callback may read all units or re-enter. Never hold the writer lock around external code.
        for ((key, view) in changed) {
            for (listener in projections.listeners[key].orEmpty()) {
                if (sessions[header.id] !== projections) return
                if (synchronized(projections) { projections.lastChange[key] !== stamp }) break
                runCatching { listener(view, frame.through) }
            }
        }
    }

    /**
     * 读取一个会话的投影状态快照。
     */
    fun <S> stateOf(sessionId: String, key: Any): S? {
        val projections = sessions[sessionId] ?: return null
        return projections.frame.states[key.toString()] as? S
    }

    /**
     * 读取一个会话的投影客户端视图。
     */
    fun <V> viewOf(sessionId: String, key: Any): V? {
        val projections = sessions[sessionId] ?: return null
        val state = projections.frame.states[key.toString()] ?: return null
        val definition = definitions[key.toString()] as? ProjectionDefinition<Any, Any> ?: return null
        return definition.view(state) as? V
    }

    /**
     * 订阅一个投影的变更。
     *
     * @return 取消订阅函数
     */
    fun onChange(sessionId: String, key: Any, listener: ProjectionChangeListener): () -> Unit {
        val projections = sessions.computeIfAbsent(sessionId) { SessionProjections() }
        val listeners = projections.listeners.computeIfAbsent(key.toString()) { java.util.concurrent.CopyOnWriteArrayList() }
        listeners.add(listener)
        return { listeners.remove(listener) }
    }

    /**
     * 删除一个会话的所有投影（会话删除时调用）。
     */
    fun removeSession(sessionId: String) {
        sessions.remove(sessionId)
    }

    /**
     * 清空所有投影（全局重置）。
     */
    fun clear() {
        sessions.clear()
    }
}