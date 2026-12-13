package top.wkbin.tianxuan.harness.mcp

import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.withContext
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import top.wkbin.tianxuan.core.common.logging.AppLogger
import top.wkbin.tianxuan.core.database.McpServerRepository
import top.wkbin.tianxuan.core.model.McpConnectionState
import top.wkbin.tianxuan.core.model.McpServerConfig
import top.wkbin.tianxuan.core.model.McpToolInfo
import top.wkbin.tianxuan.core.model.McpTransportType
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.events.AgentEventLogger
import top.wkbin.tianxuan.runtime.LinuxRuntime
import kotlin.time.Duration.Companion.milliseconds

/** Thin MCP registry coordinator; transports own protocol and process details. */
class McpManager(
    private val repository: McpServerRepository,
    private val stdio: McpStdioTransport,
    private val http: McpHttpTransport,
    private val commandBuilder: McpCommandBuilder,
    private val linuxRuntime: LinuxRuntime,
    private val logger: AppLogger,
    private val agentEventLogger: AgentEventLogger,
) {
    private val discoveryMutexes = ConcurrentHashMap<String, Mutex>()
    private val lastErrors = ConcurrentHashMap<String, String>()
    /**
     * 工具发现失败冷却：server id → 冷却截止时间戳 / 连续失败次数。
     *
     * 失败后仅移除缓存、下一轮继续重试，会让持续故障的服务（实测某 sqlite MCP 累计 1,940 次
     * 发现失败、其中 79 次是 8s 超时）在每一轮对话和每次子智能体初始化时都重新空耗一遍超时。
     * 传输层各自有冷却，但 SSE/STDIO 之外的失败路径（如 tools/list 报错）不写冷却，
     * 因此在管理器这一层统一兜底：指数退避，成功即清零。
     */
    private val discoveryCooldownUntil = ConcurrentHashMap<String, Long>()
    private val discoveryFailureStreak = ConcurrentHashMap<String, Int>()
    private val _connectionStates = MutableStateFlow<Map<String, McpConnectionState>>(emptyMap())
    val connectionStates: StateFlow<Map<String, McpConnectionState>> = _connectionStates.asStateFlow()

    private fun runtimeReady(server: McpServerConfig) =
        server.transportType != McpTransportType.STDIO || linuxRuntime.state.value is RuntimeState.Ready

    private val catalog = McpToolCatalog(repository, ::runtimeReady) { id, resetBackoff ->
        lastErrors.remove(id)
        if (resetBackoff) clearDiscoveryCooldown(id)
        _connectionStates.update { it - id }
    }

    /** MCP 服务监控快照：每个 server 的连接状态、工具数、最近错误。 */
    data class McpMonitorInfo(
        val serverId: String,
        val serverName: String,
        val state: McpConnectionState,
        val toolCount: Int,
        val lastError: String?,
        val enabled: Boolean,
        val cooldownRemainingMs: Long?,
    )

    suspend fun monitorSnapshot(): List<McpMonitorInfo> = withContext(Dispatchers.IO) {
        catalog.snapshot(null) { server, entry ->
            McpMonitorInfo(
                serverId = server.id,
                serverName = server.name,
                state = _connectionStates.value[server.id] ?: McpConnectionState.UNKNOWN,
                toolCount = entry?.tools?.size ?: 0,
                lastError = getLastError(server.id),
                enabled = server.isEnabled,
                cooldownRemainingMs = remainingDiscoveryCooldownMs(server.id),
            )
        }
    }

    /**
     * 最近错误。冷却期内额外带上剩余时间：状态只显示 OFFLINE 时，用户无法区分
     * "退避中、稍后自动重试"与"真的连不上"，只会反复手动刷新。
     */
    fun getLastError(serverId: String): String? {
        val error = lastErrors[serverId] ?: return null
        val remaining = remainingDiscoveryCooldownMs(serverId) ?: return error
        return "退避中，${remaining / 1000 + 1}s 后自动重试（$error）"
    }

    suspend fun invalidateServer(serverId: String) {
        catalog.invalidate(serverId)
        // 删除后已查不到配置，修改传输类型后原连接也可能仍在。
        stdio.closeConnection(serverId)
        http.closeSession(serverId)
    }

    suspend fun refreshConnections() = withContext(Dispatchers.IO) {
        val servers = catalog.snapshot(null) { server, _ -> server }
        coroutineScope {
            servers.map { server -> launch { refresh(server) } }.joinAll()
        }
    }

    /** 开关仅影响当前服务，避免重新启动和探测列表里的其他 MCP 服务。 */
    suspend fun refreshConnection(serverId: String) = withContext(Dispatchers.IO) {
        val server = repository.findById(serverId)
        if (server == null) invalidateServer(serverId) else refresh(server)
    }

    private suspend fun refresh(server: McpServerConfig) {
        if (!server.isEnabled) {
            invalidateServer(server.id)
            return
        }
        // 连通性不代表工具清单仍有效：刷新无条件撤销原清单，但不额外发起 tools/list。
        val entry = catalog.bind(server.id, null, refresh = true, expected = server) ?: return
        val bound = boundConfig(entry)
        if (!catalog.current(entry) { state(server.id, McpConnectionState.CHECKING) }) return
        val online = withTimeoutOrNull(DISCOVERY_TIMEOUT_MS.milliseconds) { transport(bound).check(bound) } ?: false
        catalog.current(entry) {
            if (entry.tools == null) state(server.id, if (online) McpConnectionState.ONLINE else McpConnectionState.OFFLINE)
        }
    }

    /** 仅 inspect 按需发现。工作区来自当前请求，而非上一次调用的全局记录。 */
    suspend fun discoverServerTools(serverId: String, workspace: String = ""): List<McpToolInfo> =
        withContext(Dispatchers.IO) {
            val entry = catalog.bind(serverId, workspace) ?: return@withContext emptyList()
            entry.tools?.let { return@withContext it.toList() }
            val server = entry.server
            discoveryMutexes.computeIfAbsent(server.id) { Mutex() }.withLock {
                if (!catalog.current(entry)) return@withLock emptyList()
                entry.tools?.let { return@withLock it.toList() }
                if (server.transportType == McpTransportType.STDIO && !awaitLinuxRuntimeReady(linuxRuntime.state)) {
                    catalog.current(entry) {
                        lastErrors[server.id] = RUNTIME_NOT_READY_MSG
                        state(server.id, McpConnectionState.OFFLINE)
                    }
                    return@withLock emptyList()
                }
                val bound = boundConfig(entry)
                // 退避窗口内直接跳过：持续故障的服务不该在每轮对话和每次
                // 子智能体初始化时都重新空耗一遍发现超时。
                remainingDiscoveryCooldownMs(server.id)?.let { remaining ->
                    catalog.current(entry) { state(server.id, McpConnectionState.OFFLINE) }
                    logger.w(
                        "MCP[${server.name}] 工具发现冷却中（剩余 ${remaining / 1000}s，" +
                            "连续失败 ${discoveryFailureStreak[server.id] ?: 0} 次），本轮跳过；" +
                            "最近错误：${lastErrors[server.id] ?: "未知"}",
                    )
                    return@withLock emptyList<McpToolInfo>()
                }
                // 总超时兜底：沙箱会话拉起或 MCP 进程挂起时不能阻塞每轮对话（挂起是无日志的），
                // 超时按失败处理，本轮不注入该服务工具，退避到期后重试。
                agentEventLogger.log(DISCOVERY_LOG_SESSION, "McpDiscovery", "MCP[${server.name}] 工具发现开始（transport=${server.transportType}）")
                val startedAt = System.currentTimeMillis()
                if (!catalog.current(entry, requireReady = true)) return@withLock emptyList()
                val result = cancellableResult { discoverWithTimeout(bound) }
                result.onSuccess {
                    agentEventLogger.log(
                        DISCOVERY_LOG_SESSION,
                        "McpDiscovery",
                        "MCP[${server.name}] 发现 ${it.size} 个工具，耗时 ${System.currentTimeMillis() - startedAt}ms",
                    )
                    val tools = it.toList()
                    val accepted = catalog.current(entry, requireReady = true) {
                        entry.verifiedAt = System.currentTimeMillis()
                        entry.tools = tools
                        lastErrors.remove(server.id)
                        clearDiscoveryCooldown(server.id)
                        state(server.id, McpConnectionState.ONLINE)
                    }
                    if (!accepted) return@withLock emptyList()
                }.onFailure {
                    agentEventLogger.log(
                        DISCOVERY_LOG_SESSION,
                        "McpDiscovery",
                        "MCP[${server.name}] 工具发现失败，耗时 ${System.currentTimeMillis() - startedAt}ms：${it.message ?: it::class.simpleName}",
                        it,
                    )
                    val msg = it.message ?: "工具发现异常"
                    var cooldownMs = 0L
                    val accepted = catalog.current(entry) {
                        lastErrors[server.id] = msg
                        cooldownMs = recordDiscoveryFailure(server.id)
                        state(server.id, McpConnectionState.OFFLINE)
                    }
                    if (!accepted) return@withLock emptyList()
                    // 静默失败会让"模型不调用 MCP 工具"无从排查，这里必须留下线索；
                    // 冷却期内的重复失败只记一行，不再打整段堆栈刷屏。
                    val inCooldown = msg.contains("冷却中")
                    logger.w(
                        "MCP[${server.name}] 工具发现失败，本轮对话不注入该服务的工具" +
                            "（后续 ${cooldownMs / 1000}s 内不再重试）: $msg",
                        if (inCooldown) null else it,
                    )
                }
                result.getOrDefault(emptyList())
            }
        }

    /** 保留禁用服务的资源回收。只关闭已打开的连接，不探测服务。 */
    private suspend fun sweepDisabledServers() {
        repository.servers.first().filterNot { it.isEnabled }.forEach { invalidateServer(it.id) }
    }

    /** 旧接口同样只返回当前范围已核验的工具；不触发连接或批量探测。 */
    suspend fun getActiveMcpTools(workspace: String = ""): List<McpToolInfo> {
        sweepDisabledServers()
        return catalog.snapshot(workspace) { _, entry -> entry?.tools.orEmpty() }.flatten()
    }

    /** 只读取启用状态、与当前工作区匹配的工具数量和已知连接状态。 */
    suspend fun enabledServerSummaries(workspace: String = ""): List<EnabledServerSummary> {
        sweepDisabledServers()
        return catalog.snapshot(workspace) { server, entry ->
            if (!server.isEnabled) null else EnabledServerSummary(
                id = server.id,
                name = server.name,
                cachedToolCount = entry?.tools?.size ?: 0,
                connected = entry != null && connectionStates.value[server.id] == McpConnectionState.ONLINE,
            )
        }.filterNotNull()
    }

    suspend fun cachedToolsOf(serverId: String, workspace: String = ""): List<McpToolInfo> =
        catalog.lookup(serverId, workspace)?.tools.orEmpty().toList()

    /** 不因旧 call 自动连接新地址；当前配置、工作区与已检查的清单必须同时匹配。 */
    suspend fun executeCapabilityTool(
        serverId: String,
        toolName: String,
        arguments: JsonObject,
        workspace: String = "",
        requestedAt: Long = System.currentTimeMillis(),
        approvalKey: Pair<String, String>? = null,
    ): Pair<Boolean, String> = withContext(Dispatchers.IO) {
        val match = resolveTool(serverId, toolName, workspace) ?: return@withContext false to INSPECT_REQUIRED
        executeChecked(match.first, match.second, arguments, requestedAt, approvalKey)
    }

    private suspend fun resolveTool(serverId: String, toolName: String, workspace: String): Pair<McpToolCatalog.Entry, McpToolInfo>? {
        val entry = catalog.lookup(serverId, workspace) ?: return null
        val tool = entry.tools?.singleOrNull { it.serverId == serverId && it.name == toolName } ?: return null
        return entry to tool
    }

    /** 绑定到实际的代际对象，不用时间戳判断等审批期间是否发生了换代。 */
    internal suspend fun pinApproval(sessionId: String, call: ToolCall, workspace: String): Boolean {
        val match = if (call.rawToolName == "use_capability") {
            val id = call.args["server"]?.jsonPrimitive?.content?.trim() ?: return false
            val name = call.args["tool"]?.jsonPrimitive?.content?.trim() ?: return false
            resolveTool(id, name, workspace)
        } else resolveLegacy(call.rawToolName.orEmpty(), workspace)
        val (entry, tool) = match ?: return false
        if (call.createdAt < entry.verifiedAt) return false
        return catalog.current(entry) { entry.remember(sessionId to call.id, tool.name) }
    }

    /** 设置页的临时草稿测试不属于会话 inspect，不能写入运行清单。 */
    suspend fun testServer(server: McpServerConfig): Result<List<McpToolInfo>> = withContext(Dispatchers.IO) {
        val entry = catalog.bind(server.id, null, refresh = true, expected = server)
        // 仅无历史的未保存候选项可单独测试。已禁用、已删除、配置不符不能降级为草稿。
        fun unavailable() = Result.failure<List<McpToolInfo>>(
            IllegalStateException("服务未启用、配置已变更或测试已失效。请先保存并启用当前配置，再重新测试。"),
        )
        suspend fun unsaved() = server.isEnabled && repository.findById(server.id) == null &&
            repository.revisionOf(server.id) == 0L
        if (entry == null && !unsaved()) return@withContext unavailable()
        val result = cancellableResult { discoverWithTimeout(entry?.let(::boundConfig) ?: server) }
        val current = if (entry == null) unsaved() else catalog.current(entry) {
            if (entry.tools == null) {
                state(server.id, if (result.isSuccess) McpConnectionState.ONLINE else McpConnectionState.OFFLINE)
            }
        }
        if (current) result else unavailable()
    }

    /** 兼容历史名称，但绝不为猜测的名字主动发现工具，歧义名称也不执行。 */
    suspend fun executeTool(
        fullToolName: String,
        arguments: JsonObject,
        workspace: String = "",
        requestedAt: Long = System.currentTimeMillis(),
        approvalKey: Pair<String, String>? = null,
    ): Pair<Boolean, String> = withContext(Dispatchers.IO) {
        val match = resolveLegacy(fullToolName, workspace) ?: return@withContext false to INSPECT_REQUIRED
        executeChecked(match.first, match.second, arguments, requestedAt, approvalKey)
    }

    private suspend fun resolveLegacy(fullToolName: String, workspace: String): Pair<McpToolCatalog.Entry, McpToolInfo>? {
        if (!fullToolName.startsWith("mcp__")) return null
        val parsed = fullToolName.removePrefix("mcp__").substringBefore("__")
        return catalog.snapshot(null) { server, entry ->
            if (entry == null || entry.workspace != workspace ||
                (server.id != parsed && !McpToolApiName.isServerPrefix(fullToolName, server.id))
            ) emptyList() else entry.tools.orEmpty()
                .filter { it.serverId == server.id && McpToolApiName.matches(it, fullToolName) }
                .map { entry to it }
        }.flatten().singleOrNull()
    }

    private suspend fun executeChecked(
        entry: McpToolCatalog.Entry,
        tool: McpToolInfo,
        arguments: JsonObject,
        requestedAt: Long,
        approvalKey: Pair<String, String>?,
    ): Pair<Boolean, String> {
        val server = entry.server
        val bound = boundConfig(entry)
        var authorizedBinding = false
        val current = catalog.current(entry) {
            authorizedBinding = if (approvalKey == null) requestedAt >= entry.verifiedAt
                else entry.consume(approvalKey, tool.name)
        }
        if (!current || !authorizedBinding) return false to INSPECT_REQUIRED
        val result = cancellableResult { transport(bound).execute(bound, tool.name, arguments) }
        if (!catalog.current(entry)) return false to "MCP 清单已失效，已丢弃迟到的结果。操作可能已发生，请核实，勿自动重试。"
        return result
            .onFailure { logger.e("MCP[${server.name}] 工具 ${tool.name} 执行异常: ${it.message}", it) }
            .onSuccess { (ok, output) ->
                if (!ok) logger.w("MCP[${server.name}] 工具 ${tool.name} 返回错误: ${secretRedactor.redact(output.take(500))}")
            }
            .getOrElse { false to "MCP 工具执行异常：${it.message ?: it::class.simpleName}" }
    }

    private suspend fun discoverWithTimeout(server: McpServerConfig): List<McpToolInfo> =
        withTimeoutOrNull(DISCOVERY_TIMEOUT_MS.milliseconds) { transport(server).discover(server) }
            ?: error("工具发现超时（${DISCOVERY_TIMEOUT_MS / 1000}s）：沙箱会话或 MCP 进程可能已挂起")

    private suspend fun <T> cancellableResult(block: suspend () -> T): Result<T> = try {
        Result.success(block())
    } catch (cancellation: CancellationException) {
        throw cancellation
    } catch (throwable: Throwable) {
        Result.failure(throwable)
    }

    private fun state(id: String, state: McpConnectionState) { _connectionStates.update { it + (id to state) } }

    /** use_capability list 的单服务摘要：不启动进程，工具数为缓存命中数。 */
    data class EnabledServerSummary(
        val id: String,
        val name: String,
        val cachedToolCount: Int,
        val connected: Boolean,
    )

    /**
     * 仍在冷却期时返回剩余毫秒；否则返回 null 表示可以尝试发现。
     *
     * 纯读：过期项不在这里清理（读路径带副作用会让并发下的判定依赖调用顺序），
     * 到期后自然不再命中，下次失败或成功时会被覆盖/清除。
     */
    private fun remainingDiscoveryCooldownMs(serverId: String): Long? =
        discoveryCooldownUntil[serverId]?.minus(System.currentTimeMillis())?.takeIf { it > 0L }

    /** 记录一次发现失败并推进退避，返回本次生效的冷却时长。 */
    private fun recordDiscoveryFailure(serverId: String): Long {
        val streak = discoveryFailureStreak.merge(serverId, 1) { old, delta -> old + delta } ?: 1
        val cooldown = mcpDiscoveryCooldownMs(streak)
        discoveryCooldownUntil[serverId] = System.currentTimeMillis() + cooldown
        return cooldown
    }

    private fun clearDiscoveryCooldown(serverId: String) {
        discoveryCooldownUntil.remove(serverId)
        discoveryFailureStreak.remove(serverId)
    }

    private fun boundConfig(entry: McpToolCatalog.Entry): McpServerConfig =
        commandBuilder.bindWorkspaceRepository(entry.server, entry.workspace)

    private fun transport(server: McpServerConfig): McpTransport = when (server.transportType) {
        McpTransportType.STDIO -> stdio
        McpTransportType.SSE -> http
    }

    private companion object {
        const val INSPECT_REQUIRED = "未找到当前工作区已核验的唯一 MCP 工具。请先确认服务已启用，再用 inspect 核对清单。"

        // 工具错误输出可能含敏感信息（环境变量/密钥片段），日志前先脱敏。
        private val secretRedactor = top.wkbin.tianxuan.core.security.SecretRedactor()

        /** 单服务器工具发现总超时：覆盖沙箱会话拉起 + initialize + tools/list，超时即本轮跳过注入。 */
        const val DISCOVERY_TIMEOUT_MS = 8_000L

        /** 工具发现无会话上下文，agent 事件日志用占位 sessionId。 */
        const val DISCOVERY_LOG_SESSION = "-"

        const val RUNTIME_NOT_READY_MSG = "Linux runtime is not ready. Call initialize() first."
    }
}

/** 首次发现失败后的冷却时长。 */
internal const val MCP_DISCOVERY_COOLDOWN_BASE_MS = 30_000L

/** 冷却上限：持续故障的服务最多每 5 分钟重试一次。 */
internal const val MCP_DISCOVERY_COOLDOWN_MAX_MS = 5 * 60_000L

/**
 * 发现失败的指数退避：30s → 1min → 2min → 4min → 5min（上限）。
 *
 * 一次性故障只推迟半分钟，用户几乎察觉不到；长期故障的服务不再每轮对话都空耗一遍
 * 8s 发现超时，启动与子智能体初始化因此不被拖慢。
 */
internal fun mcpDiscoveryCooldownMs(failureStreak: Int): Long {
    if (failureStreak <= 1) return MCP_DISCOVERY_COOLDOWN_BASE_MS
    val shift = (failureStreak - 1).coerceAtMost(MAX_COOLDOWN_SHIFT)
    return (MCP_DISCOVERY_COOLDOWN_BASE_MS shl shift).coerceAtMost(MCP_DISCOVERY_COOLDOWN_MAX_MS)
}

private const val MAX_COOLDOWN_SHIFT = 16
