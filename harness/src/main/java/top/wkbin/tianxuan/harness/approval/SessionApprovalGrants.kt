package top.wkbin.tianxuan.harness.approval

import top.wkbin.tianxuan.core.database.AgentApprovalRequestEntity
import top.wkbin.tianxuan.harness.ApprovalPolicyEngine
import top.wkbin.tianxuan.harness.HarnessApiMapper
import top.wkbin.tianxuan.harness.ToolCall

/**
 * 只记住用户勾选且已成功的精确操作。工具、工作区、风险或序列化参数有一处
 * 不同就重新询问；不按命令前缀、父目录或服务名授权。仅在进程内保存参数摘要。
 */
class SessionApprovalGrants {
    private data class Scope(val workspace: String, val tool: String, val risk: String, val argsHash: String)

    private val grants = mutableMapOf<String, LinkedHashSet<Scope>>()

    internal fun isGranted(sessionId: String, workspace: String, call: ToolCall, riskLevel: String): Boolean {
        val tool = HarnessApiMapper.apiName(call.tool)
        if (call.rawToolName != null && call.rawToolName != tool) return false
        if (!eligible(sessionId, workspace, tool, riskLevel)) return false
        val scope = Scope(workspace, tool, riskLevel, ApprovalPolicyEngine.argsHash(call.args.toString()))
        return synchronized(grants) { grants[sessionId]?.contains(scope) == true }
    }

    /** 仅由审批恢复路径在用户明确选择、执行成功且结果落库后传入原请求。 */
    internal fun grant(request: AgentApprovalRequestEntity) {
        if (!canRemember(request) || request.expiresAt <= System.currentTimeMillis()) return
        if (request.argsHash != ApprovalPolicyEngine.argsHash(request.argumentsJson)) return
        val scope = Scope(request.workspace, request.toolName, request.riskLevel, request.argsHash)
        synchronized(grants) {
            val entries = grants.getOrPut(request.sessionId) { LinkedHashSet() }
            entries.remove(scope)
            entries.add(scope)
            if (entries.size > MAX_GRANTS_PER_SESSION) entries.remove(entries.first())
        }
    }

    fun revokeSession(sessionId: String) {
        synchronized(grants) { grants.remove(sessionId) }
    }

    companion object {
        private const val MAX_GRANTS_PER_SESSION = 64

        // 明确列出可记忆的内置操作。MCP 的配置、清单或实现可变，必须按次核验；
        // 宿主、高风险、未知工具和缺少工作区或参数摘要的旧请求也只允许单次审批。
        private val eligibleTools = setOf("write", "edit", "base", "process", "download", "build_script")

        private fun eligible(sessionId: String, workspace: String, tool: String, risk: String) =
            sessionId.isNotBlank() && workspace.isNotBlank() && tool in eligibleTools && risk == "normal"

        fun canRemember(request: AgentApprovalRequestEntity): Boolean =
            request.status == AgentApprovalRequestEntity.STATUS_PENDING &&
                request.argsHash.isNotBlank() &&
                eligible(request.sessionId, request.workspace, request.toolName, request.riskLevel)
    }
}
