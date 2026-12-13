package top.wkbin.tianxuan.harness.mcp

import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import top.wkbin.tianxuan.core.database.McpServerRepository
import top.wkbin.tianxuan.core.model.McpServerConfig
import top.wkbin.tianxuan.core.model.McpToolInfo

/**
 * 一份清单只属于一次启用配置和一个工作区。Entry 以对象身份代表这一代；
 * 刷新或切换后，即使配置改回原值，旧异步结果也不能覆盖新一代。
 * 锁只保护本机设置读取与提交，不跨越任何传输、运行时等待或日志写入。
 */
internal class McpToolCatalog(
    private val repository: McpServerRepository,
    private val runtimeReady: (McpServerConfig) -> Boolean,
    private val onDiscard: (String, Boolean) -> Unit,
) {
    internal class Entry(
        val server: McpServerConfig,
        val workspace: String,
        val revision: Long,
    ) {
        @Volatile var verifiedAt = Long.MAX_VALUE
        @Volatile var tools: List<McpToolInfo>? = null

        // 仅绑定已有审批请求，不授予权限。只在 current 锁内使用；换代整表失效。
        private val pending = linkedMapOf<Pair<String, String>, String>()
        fun remember(key: Pair<String, String>, tool: String) {
            pending[key] = tool
            if (pending.size > 64) pending.remove(pending.keys.first())
        }
        fun consume(key: Pair<String, String>, tool: String): Boolean = pending.remove(key) == tool
    }

    private val mutex = Mutex()
    private val entries = mutableMapOf<String, Entry>()

    private fun discard(id: String, resetBackoff: Boolean = true) {
        entries.remove(id)?.tools = null
        onDiscard(id, resetBackoff)
    }

    suspend fun invalidate(id: String) = mutex.withLock { discard(id) }

    private fun valid(id: String, server: McpServerConfig?, workspace: String?): Entry? {
        val entry = entries[id] ?: return null
        val sameConfig = server == entry.server && repository.revisionOf(id) == entry.revision
        if (sameConfig && (workspace == null || entry.workspace == workspace) &&
            (entry.tools == null || runtimeReady(entry.server))
        ) return entry
        // 单纯切换工作区不应绕过同一服务的失败退避。
        discard(id, resetBackoff = !sameConfig)
        return null
    }

    /** 只有显式 inspect / 设置页刷新能创建一代；call 不得绑定新配置或启动发现。 */
    suspend fun bind(
        id: String,
        workspace: String?,
        refresh: Boolean = false,
        expected: McpServerConfig? = null,
    ): Entry? = mutex.withLock {
        val revision = repository.revisionOf(id)
        val server = repository.findById(id)
        val previous = valid(id, server, workspace)
        if (server?.isEnabled != true || repository.revisionOf(id) != revision ||
            (expected != null && expected != server)
        ) return@withLock null
        if (previous != null && !refresh) return@withLock previous
        if (refresh) discard(id)
        Entry(server, workspace ?: previous?.workspace.orEmpty(), revision).also { entries[id] = it }
    }

    suspend fun lookup(id: String, workspace: String): Entry? = mutex.withLock {
        valid(id, repository.findById(id), null)?.takeIf { it.workspace == workspace }
    }

    /** 只重新验证发起请求的那一代；迟到的成功/失败都不能修改新一代状态。 */
    suspend fun current(entry: Entry, requireReady: Boolean = false, commit: () -> Unit = {}): Boolean = mutex.withLock {
        val id = entry.server.id
        if (entries[id] !== entry || valid(id, repository.findById(id), entry.workspace) !== entry) {
            return@withLock false
        }
        if (requireReady && !runtimeReady(entry.server)) {
            discard(id, resetBackoff = false)
            return@withLock false
        }
        commit()
        true
    }

    /** 只读设置，不触发发现。清掉已删除项并在同一快照内读取清单和状态。 */
    suspend fun <T> snapshot(workspace: String?, project: (McpServerConfig, Entry?) -> T): List<T> =
        mutex.withLock {
            val servers = repository.servers.first()
            val byId = servers.associateBy { it.id }
            entries.keys.toList().forEach { valid(it, byId[it], workspace) }
            servers.map { project(it, entries[it.id]) }
        }
}
