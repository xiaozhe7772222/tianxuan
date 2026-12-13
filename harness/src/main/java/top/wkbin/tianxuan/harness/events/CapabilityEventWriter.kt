package top.wkbin.tianxuan.harness.events

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import top.wkbin.tianxuan.core.database.AgentSkillRepository
import top.wkbin.tianxuan.core.database.McpServerRepository
import top.wkbin.tianxuan.harness.CapabilityEvent
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.ModelConfig
import top.wkbin.tianxuan.harness.ToolCallMode
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.skill.resolveSkillMentions
import top.wkbin.tianxuan.harness.projection.LiveMessagePort

import top.wkbin.tianxuan.harness.mcp.McpManager

/**
 * @提及 能力事件写入器：当用户消息提及技能或 MCP 服务时，
 * 在会话内插入一条幂等的 [CapabilityEvent] 展示卡片（同一用户消息下不重复）。
 */
class CapabilityEventWriter(
    private val port: LiveMessagePort,
    private val skillRepository: AgentSkillRepository,
    private val mcpServerRepository: McpServerRepository,
    private val mcpManager: McpManager? = null,
) {
    suspend fun writeIfMentioned(
        sessionId: String,
        userMessageId: String,
        mentionedNames: Set<String>,
        model: ModelConfig,
    ) {
        if (model.pureChatMode || mentionedNames.isEmpty()) return
        if (userMessageId.isBlank()) return
        val existing = port.snapshot(sessionId)
        writeSkillEvents(existing, sessionId, userMessageId, mentionedNames)
        // 默认代理模式不生成 MCP 提及卡。兼容旧清单时也不能将其当成在线证明。
        if (model.toolCallMode != ToolCallMode.DISABLED && model.dynamicMcpTools.isNotEmpty()) {
            writeMcpEvents(existing, sessionId, userMessageId, mentionedNames, model)
        }
    }

    private suspend fun writeSkillEvents(
        existing: List<HarnessMessage>,
        sessionId: String,
        userMessageId: String,
        mentionedNames: Set<String>,
    ) {
        val allSkills = runCatching { skillRepository.allSkills.first() }.getOrDefault(emptyList())
        val text = existing.filterIsInstance<UserMessage>().lastOrNull { it.id == userMessageId }?.text
        // UI 卡片与本轮系统提示使用同一套技能选择规则。原文可用时，不沿用截短的通用提及。
        val skills = resolveSkillMentions(
            allSkills,
            listOfNotNull(text),
            explicitNames = if (text == null) mentionedNames else emptySet(),
        ).selected
        skills.forEach { skill ->
            appendEventOnce(
                existing,
                sessionId,
                id = "skill:$userMessageId:${skill.id}",
                kind = CapabilityEvent.Kind.SKILL,
                name = skill.name,
                description = skill.description,
            )
        }
    }

    private suspend fun writeMcpEvents(
        existing: List<HarnessMessage>,
        sessionId: String,
        userMessageId: String,
        mentionedNames: Set<String>,
        model: ModelConfig,
    ) {
        // 写入卡片前丢弃服务的连接配置，只保留展示所需的本地字段。
        data class Mention(val id: String, val name: String, val enabled: Boolean?)
        val configured = try {
            mcpServerRepository.servers.first().map { Mention(it.id, it.name, it.isEnabled) }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            emptyList()
        }
        val snapshots = model.dynamicMcpTools.groupBy { it.serverId }
        val snapshotNames = snapshots.map { (id, tools) -> Mention(id, tools.first().serverName, null) }
        (configured + snapshotNames)
            .distinctBy { it.id }
            .filter { it.id.lowercase() in mentionedNames || it.name.lowercase() in mentionedNames }
            .forEach { (serverId, serverName, enabled) ->
                // 仅引用本地状态；不发起发现，也不把底层错误细节写入聊天记录。
                val count = snapshots[serverId].orEmpty().distinctBy { it.name }.size
                val desc = when {
                    enabled == null -> "未核实本地配置，不能确认可用"
                    !enabled -> "本地已停用"
                    mcpManager?.getLastError(serverId) != null -> "上次检测异常，当前状态未核验"
                    count > 0 -> "未核验可用性，清单记录 $count 个工具"
                    else -> "清单未列出工具，未发起检测"
                }
                appendEventOnce(
                    existing,
                    sessionId,
                    id = "mcp:$userMessageId:$serverId",
                    kind = CapabilityEvent.Kind.MCP,
                    name = serverName,
                    description = desc,
                )
            }
    }

    private suspend fun appendEventOnce(
        existing: List<HarnessMessage>,
        sessionId: String,
        id: String,
        kind: CapabilityEvent.Kind,
        name: String,
        description: String,
    ) {
        if (existing.none { message -> message is CapabilityEvent && message.id == id }) {
            port.append(sessionId, CapabilityEvent(id, System.currentTimeMillis(), kind, name, description))
        }
    }
}
