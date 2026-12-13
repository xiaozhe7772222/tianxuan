package top.wkbin.tianxuan.ui.chat

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import top.wkbin.tianxuan.ui.components.RuntimeButton as Button
import top.wkbin.tianxuan.ui.components.RuntimeCheckbox as Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import top.wkbin.tianxuan.ui.components.RuntimeOutlinedButton as OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import top.wkbin.tianxuan.ui.components.RuntimeTextButton as TextButton
import top.wkbin.tianxuan.ui.components.RuntimeLinearProgressIndicator as LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import top.wkbin.tianxuan.feature.chat.R
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import top.wkbin.tianxuan.core.database.AgentApprovalRequestEntity
import top.wkbin.tianxuan.feature.a2uipoc.A2uiPocSurfaceCard
import top.wkbin.tianxuan.harness.AskUserQuestions
import top.wkbin.tianxuan.harness.approval.SessionApprovalGrants

/** 工具调用卡与审批请求卡。 */
private val DotRunning = Color(0xFFB25E00)
private val DotSuccess = Color(0xFF2E7D32)
private val DotFailed = Color(0xFFBA1A1A)
private val DiffAddedColor = Color(0xFF2E7D32)
private val DiffDeletedColor = Color(0xFFC62828)

@Composable
internal fun ToolCard(
    call: ToolCall,
    result: ToolResult?,
    phase: ToolPhase,
    workspace: String,
    onOpenFile: ((String, String) -> Unit)?,
    running: Boolean,
    liveStatus: String?,
    showReasoning: Boolean = false,
    defaultExpanded: Boolean = false,
    onRetry: () -> Unit = {},
) {
    var expanded by remember(call.id) { mutableStateOf(false) }
    val active = phase == ToolPhase.RUNNING
    val dotColor = when (phase) {
        ToolPhase.RUNNING, ToolPhase.WAITING -> DotRunning
        ToolPhase.SUCCESS -> DotSuccess
        ToolPhase.FAILURE -> DotFailed
        else -> MaterialTheme.colorScheme.onSurfaceVariant
    }
    val stateLabel = stringResource(phase.label)
    val showState = phase != ToolPhase.SUCCESS && phase != ToolPhase.FAILURE && !active
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterStart) {
        Column(
            Modifier.fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            if (showReasoning) {
                call.reasoning?.takeIf { it.isNotBlank() }
                    ?.let {
                        ThinkingBlock(
                            id = call.id,
                            reasoning = it,
                            defaultExpanded = defaultExpanded,
                        )
                    }
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(6.dp))
                    .clickable { expanded = !expanded }
                    .padding(vertical = 1.dp),
            ) {
                Box(
                    modifier = Modifier.size(16.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    val dotModifier = if (showState) Modifier else Modifier.semantics { contentDescription = stateLabel }
                    Box(dotModifier.size(6.dp).clip(CircleShape).background(dotColor))
                }
                Text(
                    if (call.tool == HarnessTool.MCP) stringResource(R.string.chat_call_tool) else toolName(call.tool, call.rawToolName),
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 11.5.sp,
                    ),
                    color = MaterialTheme.colorScheme.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    if (call.tool == HarnessTool.MCP) {
                        "${toolName(call.tool, call.rawToolName)} · ${toolArgsSummary(call)}"
                    } else {
                        toolArgsSummary(call)
                    },
                    style = MaterialTheme.typography.bodySmall.copy(fontSize = 11.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                // 代码改动统计徽章 (+N -M)
                val diffStat = remember(call, result) {
                    if (call.tool == HarnessTool.WRITE || call.tool == HarnessTool.EDIT) parseDiffStat(call, result) else null
                }
                diffStat?.let { (added, deleted) ->
                    DiffStatBadge(added = added, deleted = deleted)
                }
                val durationText = if (showState) stateLabel else if (result != null) {
                    formatChatDuration(result.durationMs ?: (result.createdAt - call.createdAt).coerceAtLeast(0L))
                } else if (active) {
                    var elapsed by remember(call.id) { mutableStateOf(0L) }
                    LaunchedEffect(call.id) {
                        while (true) {
                            elapsed = (System.currentTimeMillis() - call.createdAt).coerceAtLeast(0L)
                            // 500ms 刷新足够展示秒级耗时；过密轮询会让长会话持续重组抖动
                            delay(500)
                        }
                    }
                    formatChatDuration(elapsed)
                } else {
                    null
                }
                durationText?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.5.sp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                        fontFamily = FontFamily.Monospace,
                    )
                }
                RuntimeIcon(
                    if (expanded) RuntimeIconName.ChevronDown else RuntimeIconName.ChevronRight,
                    Modifier.size(11.dp),
                    MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
                )
            }

            val downloadingPrefix = stringResource(R.string.chat_downloading_prefix)
            val verifyingDownload = stringResource(R.string.chat_verifying_download)
            val downloadStatus = liveStatus?.takeIf {
                call.tool == HarnessTool.DOWNLOAD && active &&
                    (it.startsWith(downloadingPrefix) || it.startsWith(verifyingDownload))
            }
            if (downloadStatus != null) {
                Text(
                    downloadStatus,
                    style = MaterialTheme.typography.bodySmall.copy(fontSize = 10.5.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    fontFamily = FontFamily.Monospace,
                )
                val percent = Regex("\\((\\d+)%\\)").find(downloadStatus)
                    ?.groupValues?.getOrNull(1)?.toFloatOrNull()?.div(100f)
                if (percent == null) {
                    LinearProgressIndicator(
                        modifier = Modifier.fillMaxWidth().height(2.dp),
                        color = MaterialTheme.colorScheme.primary, trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                    )
                } else {
                    LinearProgressIndicator(
                        progress = { percent },
                        modifier = Modifier.fillMaxWidth().height(2.dp),
                        color = MaterialTheme.colorScheme.primary, trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                    )
                }
            }

            // A2UI PoC：render_surface 生成的界面直接内嵌聊天流
            if (call.tool == HarnessTool.RENDER_SURFACE && result?.success == true) {
                A2uiPocSurfaceCard(call = call, modifier = Modifier.fillMaxWidth())
            }

            // 展开 Diff 与输出详情视图
            if (expanded) {
                ToolDiffView(
                    call = call,
                    result = result,
                    workspace = workspace,
                    onOpenFile = onOpenFile,
                )
                if (result != null && !running && phase != ToolPhase.WAITING && phase != ToolPhase.UNKNOWN) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                        TextButton(onClick = onRetry) {
                            RuntimeIcon(RuntimeIconName.Refresh, Modifier.size(13.dp), MaterialTheme.colorScheme.primary)
                            Spacer(Modifier.width(4.dp))
                            Text(stringResource(R.string.chat_retry_from_tool), fontSize = 11.5.sp)
                        }
                    }
                }
            }
        }
    }
}

@Composable
internal fun ApprovalRequestCard(
    request: AgentApprovalRequestEntity,
    onApprove: (rememberForSession: Boolean) -> Unit,
    onReject: () -> Unit,
) {
    val riskColor = when (request.riskLevel) {
        "critical" -> MaterialTheme.colorScheme.error
        "high" -> Color(0xFFB45309)
        else -> MaterialTheme.colorScheme.primary
    }
    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shape = RoundedCornerShape(12.dp),
        border = androidx.compose.foundation.BorderStroke(1.dp, riskColor.copy(alpha = 0.55f)),
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                RuntimeIcon(RuntimeIconName.Shield, Modifier.size(18.dp), riskColor)
                Text(stringResource(R.string.chat_approval_required), style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Bold))
                Surface(color = riskColor.copy(alpha = 0.12f), shape = RoundedCornerShape(4.dp)) {
                    Text(
                        request.riskLevel.uppercase(),
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                        style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Bold),
                        color = riskColor,
                    )
                }
            }
            Text(request.summary, style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace))
            Text(request.reason, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

            // 同一个列表位置会先后展示多张卡。不能把前一张的勾选或提交状态沿用到下一张。
            var rememberForSession by remember(request) { mutableStateOf(false) }
            var resolving by remember(request) { mutableStateOf(false) }
            var now by remember(request) { mutableStateOf(System.currentTimeMillis()) }
            LaunchedEffect(request) {
                while (request.expiresAt != Long.MAX_VALUE && request.expiresAt > now) {
                    delay(minOf(15_000L, request.expiresAt - now))
                    now = System.currentTimeMillis()
                }
            }
            val expired = request.expiresAt <= now
            val canRemember = SessionApprovalGrants.canRemember(request)
            val canAnswer = !expired && !resolving && request.status == AgentApprovalRequestEntity.STATUS_PENDING
            if (expired) {
                Text(
                    stringResource(R.string.chat_approval_expired),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.error,
                )
            } else if (request.expiresAt != Long.MAX_VALUE) {
                val minutes = (request.expiresAt - now - 1) / 60_000L + 1
                Text(
                    if (minutes == 1L) {
                        stringResource(R.string.chat_approval_expires_soon)
                    } else {
                        stringResource(R.string.chat_approval_expires_minutes, minutes)
                    },
                    style = MaterialTheme.typography.labelSmall,
                    color = if (minutes <= 2) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            if (!expired && canRemember) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .toggleable(
                            value = rememberForSession,
                            enabled = canAnswer,
                            role = Role.Checkbox,
                            onValueChange = { rememberForSession = it },
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Checkbox(checked = rememberForSession, onCheckedChange = null, enabled = canAnswer)
                    Text(
                        stringResource(R.string.chat_approval_remember_session),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else if (!expired) {
                Text(
                    stringResource(R.string.chat_approval_once),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            fun answer(approved: Boolean) {
                // 同帧连点、后台唤醒或倒计时尚未刷新时也不能重发或提交过期审批。
                if (!canAnswer || resolving) return
                now = System.currentTimeMillis()
                if (request.expiresAt <= now) return
                resolving = true
                if (approved) onApprove(canRemember && rememberForSession) else onReject()
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedButton(
                    onClick = { answer(false) },
                    enabled = canAnswer,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.chat_reject)) }
                Button(
                    onClick = { answer(true) },
                    enabled = canAnswer,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.chat_approve_continue)) }
            }
        }
    }
}

/**
 * ask_user 问题卡：渲染智能体的结构化提问（候选项 chips + 可选自定义输入），
 * 与 ApprovalRequestCard 同级复用 pending 请求流。提交答案走 resolveQuestion
 * （答案即工具结果）；「忽略」走既有拒绝路径（模型收到未回答结果）。
 * 自定义输入与选项互斥：某题输入非空时优先采用输入。
 */
@Composable
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
internal fun AskUserCard(
    request: AgentApprovalRequestEntity,
    onAnswer: (requestId: String, answersJson: String) -> Unit,
    onSkip: () -> Unit,
) {
    val questions = remember(request.id) {
        runCatching {
            AskUserQuestions.parse(
                kotlinx.serialization.json.Json.parseToJsonElement(request.argumentsJson).jsonObject,
            )
        }.getOrNull().orEmpty()
    }
    val selected = remember(request.id) { mutableStateMapOf<Int, String?>() }
    val custom = remember(request.id) { mutableStateMapOf<Int, String?>() }
    val allAnswered = questions.indices.all { index ->
        !selected[index].isNullOrBlank() || !custom[index].isNullOrBlank()
    }
    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shape = RoundedCornerShape(12.dp),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.55f)),
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                RuntimeIcon(RuntimeIconName.Chat, Modifier.size(18.dp), MaterialTheme.colorScheme.primary)
                Text(
                    stringResource(R.string.chat_ask_user_title),
                    style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Bold),
                )
            }
            if (questions.isEmpty()) {
                Text(
                    stringResource(R.string.chat_ask_user_parse_failed),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            questions.forEachIndexed { index, question ->
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        buildString {
                            question.header?.let { append("[$it] ") }
                            append(question.question)
                        },
                        style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                    )
                    if (question.options.isNotEmpty()) {
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            question.options.forEach { option ->
                                AskUserOptionChip(
                                    label = option.label,
                                    description = option.description,
                                    isSelected = selected[index] == option.label &&
                                        custom[index].isNullOrBlank(),
                                    onClick = {
                                        if (selected[index] == option.label && custom[index].isNullOrBlank()) {
                                            selected[index] = null
                                        } else {
                                            selected[index] = option.label
                                            custom.remove(index)
                                        }
                                    },
                                )
                            }
                        }
                    }
                    if (question.allowCustom) {
                        OutlinedTextField(
                            value = custom[index].orEmpty(),
                            onValueChange = { value ->
                                custom[index] = value
                                if (value.isNotBlank()) selected.remove(index)
                            },
                            modifier = Modifier.fillMaxWidth(),
                            placeholder = { Text(stringResource(R.string.chat_ask_user_custom_hint), style = MaterialTheme.typography.bodySmall) },
                            textStyle = MaterialTheme.typography.bodyMedium,
                            singleLine = true,
                        )
                    }
                }
            }
            var resolving by remember { mutableStateOf(false) }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedButton(
                    onClick = {
                        resolving = true
                        onSkip()
                    },
                    enabled = !resolving,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.chat_ask_user_skip)) }
                Button(
                    onClick = {
                        resolving = true
                        val answers = kotlinx.serialization.json.buildJsonArray {
                            questions.indices.forEach { index ->
                                val answer = custom[index]?.trim()?.ifBlank { null }
                                    ?: selected[index]?.trim()?.ifBlank { null }
                                    ?: return@forEach
                                add(
                                    kotlinx.serialization.json.buildJsonObject {
                                        put("index", index)
                                        put("answer", answer)
                                    },
                                )
                            }
                        }
                        onAnswer(request.id, answers.toString())
                    },
                    enabled = !resolving && allAnswered,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.chat_ask_user_submit)) }
            }
        }
    }
}

@Composable
private fun AskUserOptionChip(
    label: String,
    description: String?,
    isSelected: Boolean,
    onClick: () -> Unit,
) {
    Surface(
        shape = RoundedCornerShape(8.dp),
        color = if (isSelected) {
            MaterialTheme.colorScheme.primary.copy(alpha = 0.12f)
        } else {
            MaterialTheme.colorScheme.surface
        },
        border = BorderStroke(
            1.dp,
            if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
        ),
        onClick = onClick,
    ) {
        Column(Modifier.padding(horizontal = 10.dp, vertical = 6.dp)) {
            Text(
                label,
                style = MaterialTheme.typography.labelLarge,
                color = if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            )
            if (!description.isNullOrBlank()) {
                Text(
                    description,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

internal fun toolName(tool: HarnessTool, rawToolName: String? = null): String {
    if (!rawToolName.isNullOrBlank()) return rawToolName
    return when (tool) {
        HarnessTool.READ -> "read"
        HarnessTool.WRITE -> "write"
        HarnessTool.EDIT -> "edit"
        HarnessTool.BASE -> "base"
        HarnessTool.PROCESS -> "process"
        HarnessTool.HOST -> "host"
        HarnessTool.DOWNLOAD -> "download"
        HarnessTool.MEMORY -> "memory"
        HarnessTool.PLAN -> "plan"
        HarnessTool.SCRATCHPAD -> "scratchpad"
        HarnessTool.HISTORY_SEARCH -> "history.search"
        HarnessTool.HISTORY_READ -> "history.read"
        HarnessTool.BUILD_SCRIPT -> "build_script"
        HarnessTool.SUBAGENT -> "invoke_subagent"
        HarnessTool.MCP -> "mcp"
        HarnessTool.LOAD_RULE -> "load_rule"
        HarnessTool.LOAD_SKILL -> "load_skill"
        HarnessTool.COMPRESS -> "compress"
        HarnessTool.ASK_USER -> "ask_user"
        HarnessTool.RENDER_SURFACE -> "render_surface"
        HarnessTool.KNOWLEDGE -> "kb_search"
        HarnessTool.KB_ADD -> "kb_add"
        HarnessTool.KB_LIST -> "kb_list"
        HarnessTool.GOAL_CREATE -> "goal_create"
        HarnessTool.GOAL_PAUSE -> "goal_pause"
        HarnessTool.GOAL_RESUME -> "goal_resume"
        HarnessTool.GOAL_COMPLETE -> "goal_complete"
        HarnessTool.GOAL_BLOCK -> "goal_block"
        HarnessTool.GOAL_STATUS -> "goal_status"
        HarnessTool.GOAL_CLEAR -> "goal_clear"
        HarnessTool.BATCH -> "batch"
    }
}

internal fun toolArgsSummary(call: ToolCall): String {
    val entries = call.args.toMap().entries.take(3)
        .joinToString(", ") { (key, value) -> "$key=${value.toString().take(40)}" }
    return entries
}

/**
 * 代码行数增减变更徽章：类似 GitHub 的 +27 -8。
 * 绿色展示增加行数，红色展示删除行数。
 */
@Composable
internal fun DiffStatBadge(
    added: Int,
    deleted: Int,
    modifier: Modifier = Modifier,
) {
    if (added == 0 && deleted == 0) return
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(4.dp))
            .background(MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = 0.5f))
            .padding(horizontal = 4.dp, vertical = 1.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (added > 0) {
            Text(
                text = "+$added",
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    fontSize = 10.sp,
                ),
                color = DiffAddedColor,
            )
        }
        if (deleted > 0) {
            Text(
                text = "-$deleted",
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    fontSize = 10.sp,
                ),
                color = DiffDeletedColor,
            )
        }
    }
}

private val DIFF_STAT_REGEX = Regex("""DIFF_STAT:\s*\+(\d+)\s*-(\d+)""")

/**
 * 从工具输出或参数中解析代码变更统计（增加行数, 删除行数）。
 */
internal fun parseDiffStat(call: ToolCall, result: ToolResult?): Pair<Int, Int>? {
    // 若工具执行已完成且失败，不展示代码变更统计
    if (result != null && !result.success) return null

    // 优先从 ToolResult.output 中标准化 DIFF_STAT 标记提取
    if (result != null) {
        val match = DIFF_STAT_REGEX.find(result.output)
        if (match != null) {
            val added = match.groupValues[1].toIntOrNull() ?: 0
            val deleted = match.groupValues[2].toIntOrNull() ?: 0
            if (added > 0 || deleted > 0) return added to deleted
        }
    }
    // 兜底：从 ToolCall 参数中计算行数
    return when (call.tool) {
        HarnessTool.WRITE -> {
            val content = call.args["content"]?.jsonPrimitive?.contentOrNull
            if (!content.isNullOrBlank()) {
                val lines = content.lines().size
                lines to 0
            } else null
        }
        HarnessTool.EDIT -> {
            val newText = call.args["newText"]?.jsonPrimitive?.contentOrNull
            val oldText = call.args["oldText"]?.jsonPrimitive?.contentOrNull
            if (newText != null || oldText != null) {
                val added = newText?.lines()?.size ?: 0
                val deleted = oldText?.lines()?.size ?: 0
                if (added > 0 || deleted > 0) added to deleted else null
            } else null
        }
        else -> null
    }
}

