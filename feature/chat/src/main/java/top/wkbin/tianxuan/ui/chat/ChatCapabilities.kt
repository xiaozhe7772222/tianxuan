package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.database.AiModelEntity
import top.wkbin.tianxuan.core.model.AgentSkill
import top.wkbin.tianxuan.core.model.McpConnectionState
import top.wkbin.tianxuan.core.model.McpServerConfig
import top.wkbin.tianxuan.core.model.McpTransportType
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconButton
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeSwitch
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

/** Describes configuration, not an assertion that an endpoint accepted a tool call. */
internal enum class ChatToolProtocol(val label: Int) {
    NO_PROFILE(R.string.chat_protocol_no_profile),
    PURE(R.string.chat_protocol_pure),
    DISABLED(R.string.chat_protocol_disabled),
    JSON(R.string.chat_protocol_json),
    NATIVE(R.string.chat_protocol_native),
}

/** Match the profile resolution in ProviderClient. A null profile can still have a legacy fallback. */
internal fun AiModelEntity?.chatToolProtocol(): ChatToolProtocol = when {
    this == null -> ChatToolProtocol.NO_PROFILE
    pureChatMode -> ChatToolProtocol.PURE
    toolCallMode.equals("disabled", ignoreCase = true) -> ChatToolProtocol.DISABLED
    toolCallMode.equals("json", ignoreCase = true) -> ChatToolProtocol.JSON
    else -> ChatToolProtocol.NATIVE
}

internal fun List<McpServerConfig>.onlineEnabledCount(states: Map<String, McpConnectionState>): Int =
    count { it.isEnabled && states[it.id] == McpConnectionState.ONLINE }

private fun McpServerConfig.statusLabel(state: McpConnectionState?): Int = when {
    !isEnabled -> R.string.chat_mcp_state_disabled
    state == McpConnectionState.ONLINE -> R.string.chat_mcp_state_online
    state == McpConnectionState.OFFLINE -> R.string.chat_mcp_state_offline
    state == McpConnectionState.CHECKING -> R.string.chat_mcp_state_checking
    else -> R.string.chat_mcp_state_unknown
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SkillsAndMcpSheet(
    protocol: ChatToolProtocol,
    allSkills: List<AgentSkill>,
    mcpServers: List<McpServerConfig>,
    mcpConnectionStates: Map<String, McpConnectionState>,
    pinnedMentionIds: Set<String>,
    onDismiss: () -> Unit,
    onToggleSkill: (String, Boolean) -> Unit,
    onToggleMcpServer: (String, Boolean) -> Unit,
    onTogglePin: (String) -> Unit,
    onNavigateToSettings: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    var showMcp by rememberSaveable { mutableStateOf(false) }
    val skills = remember(allSkills) { allSkills.count { it.isEnabled } }
    val servers = remember(mcpServers) { mcpServers.count { it.isEnabled } }
    val online = remember(mcpServers, mcpConnectionStates) { mcpServers.onlineEnabledCount(mcpConnectionStates) }
    val pins = remember(pinnedMentionIds) { pinnedMentionIds.map { it.trim().lowercase() }.toSet() }
    val listState = rememberLazyListState()
    PlainBackdropModalBottomSheet(onDismissRequest = onDismiss) {
        // One scroll owner. Title, connection summary and settings remain reachable at 200% text.
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item("heading") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stringResource(R.string.chat_capabilities),
                        style = MaterialTheme.typography.titleLarge,
                        modifier = Modifier.weight(1f).semantics { heading() },
                    )
                    RuntimeIconButton(
                        onClick = onNavigateToSettings,
                        contentDescription = stringResource(R.string.chat_manage_capabilities),
                    ) { RuntimeIcon(RuntimeIconName.Settings, Modifier.size(21.dp)) }
                    RuntimeIconButton(onClick = onDismiss, contentDescription = stringResource(R.string.chat_close)) {
                        RuntimeIcon(RuntimeIconName.Close, Modifier.size(21.dp))
                    }
                }
            }
            item("mode") {
                RuntimeCard(
                    modifier = Modifier.fillMaxWidth(),
                    contentPadding = PaddingValues(14.dp),
                    containerColor = colors.surfaceContainerHigh,
                ) {
                    Text(
                        stringResource(protocol.label),
                        style = MaterialTheme.typography.titleSmall,
                        color = colors.onSurface,
                    )
                    Text(
                        stringResource(R.string.chat_connection_summary, online, servers),
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.padding(top = 6.dp),
                    )
                    Text(
                        stringResource(R.string.chat_connection_hint),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.onSurfaceVariant,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
            }
            item("tabs") {
                Row(
                    Modifier.fillMaxWidth().selectableGroup(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    CapabilityTab(
                        stringResource(R.string.chat_skills_count, skills, allSkills.size),
                        selected = !showMcp, modifier = Modifier.weight(1f),
                    ) { showMcp = false }
                    CapabilityTab(
                        stringResource(R.string.chat_mcp_count, servers, mcpServers.size),
                        selected = showMcp, modifier = Modifier.weight(1f),
                    ) { showMcp = true }
                }
            }
            item("hint") {
                Text(
                    stringResource(if (showMcp) R.string.chat_mcp_guide else R.string.chat_capabilities_description),
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.onSurfaceVariant,
                )
            }
            if (showMcp) {
                if (mcpServers.isEmpty()) item("no-mcp") { EmptyCatalog(R.string.chat_no_mcp) }
                items(mcpServers, key = { "mcp:" + it.id }) { server ->
                    // Never render commands, arguments or URLs: these fields can contain credentials.
                    val transport = if (server.transportType == McpTransportType.STDIO) "STDIO" else "HTTP"
                    val state = stringResource(server.statusLabel(mcpConnectionStates[server.id]))
                    CapabilityEntry(
                        title = server.name.ifBlank { server.id },
                        subtitle = "$transport  ·  $state",
                        enabled = server.isEnabled,
                        immutable = false,
                        canPin = !server.isBuiltin,
                        pinKey = pins.pinKey(server.id, server.name),
                        onTogglePin = onTogglePin,
                        onToggle = { onToggleMcpServer(server.id, it) },
                    )
                }
            } else {
                if (allSkills.isEmpty()) item("no-skills") { EmptyCatalog(R.string.chat_no_skills) }
                items(allSkills, key = { "skill:" + it.id }) { skill ->
                    CapabilityEntry(
                        title = skill.name.ifBlank { skill.id },
                        subtitle = skill.description.ifBlank { skill.category },
                        enabled = skill.isEnabled,
                        immutable = skill.isImmutable,
                        canPin = true,
                        pinKey = pins.pinKey(skill.id, skill.name),
                        onTogglePin = onTogglePin,
                        onToggle = { onToggleSkill(skill.id, it) },
                    )
                }
            }
        }
    }
}

@Composable
private fun EmptyCatalog(label: Int) {
    Text(
        stringResource(label),
        modifier = Modifier.fillMaxWidth().padding(vertical = 16.dp),
        style = MaterialTheme.typography.bodyMedium,
        textAlign = TextAlign.Center,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun CapabilityTab(label: String, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(14.dp)
    Surface(
        modifier = modifier.clip(shape).selectable(selected, role = Role.Tab, onClick = onClick),
        shape = shape,
        color = if (selected) colors.primaryContainer else colors.surfaceContainer,
    ) {
        Row(
            Modifier.heightIn(min = 48.dp).padding(8.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (selected) RuntimeIcon(RuntimeIconName.Check, Modifier.size(16.dp))
            Text(
                label,
                style = MaterialTheme.typography.labelLarge,
                modifier = Modifier.weight(1f, fill = false),
                textAlign = TextAlign.Center,
            )
        }
    }
}

internal data class CapabilityPin(val value: String, val pinned: Boolean)

/** Preserve a legacy name pin on removal; adding an id instead would leave the name pinned. */
internal fun Set<String>.pinKey(id: String, name: String): CapabilityPin {
    val normalized = id.trim().lowercase()
    val legacy = name.trim().lowercase()
    return when {
        normalized in this -> CapabilityPin(id, true)
        legacy.isNotEmpty() && legacy in this -> CapabilityPin(legacy, true)
        else -> CapabilityPin(id, false)
    }
}

@Composable
private fun CapabilityEntry(
    title: String,
    subtitle: String,
    enabled: Boolean,
    immutable: Boolean,
    canPin: Boolean,
    pinKey: CapabilityPin,
    onTogglePin: (String) -> Unit,
    onToggle: (Boolean) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        containerColor = colors.surfaceContainerLow,
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    title,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
                if (subtitle.isNotBlank()) Text(
                    subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.onSurfaceVariant,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            RuntimeSwitch(
                checked = enabled,
                onCheckedChange = onToggle,
                enabled = !immutable,
                modifier = Modifier.semantics { contentDescription = title },
            )
        }
        // Disabled and built-in services are not @ suggestion candidates. Old pins remain removable.
        if (pinKey.pinned || (enabled && canPin)) {
            val action = stringResource(if (pinKey.pinned) R.string.chat_unpin_here else R.string.chat_pin_here)
            val label = stringResource(R.string.chat_pin_action, action, title)
            RuntimeTextButton(
                onClick = { onTogglePin(pinKey.value) },
                modifier = Modifier.heightIn(min = 48.dp).semantics { contentDescription = label },
                contentPadding = PaddingValues(horizontal = 4.dp, vertical = 6.dp),
            ) {
                if (pinKey.pinned) RuntimeIcon(RuntimeIconName.Check, Modifier.size(17.dp))
                Text(action, modifier = Modifier.padding(start = if (pinKey.pinned) 6.dp else 0.dp))
            }
        }
    }
}
