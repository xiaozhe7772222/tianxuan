package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.database.AiModelEntity
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconButton
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

/** Keep Send/Stop anchored, even in split windows. Secondary actions alone can scroll. */
@Composable
internal fun ComposerActions(
    sessionId: String,
    activeModel: AiModelEntity?,
    contextUsage: ContextUsage,
    hasAttachments: Boolean,
    pickAttachment: ((Boolean) -> Unit)?,
    onOpenSkillsMcp: () -> Unit,
    onUpdateReasoning: (String?, String?) -> Unit,
    canSend: Boolean,
    sendMode: ComposerSendMode,
    running: Boolean,
    onStop: () -> Unit,
    onSend: () -> Unit,
) {
    var showReasoning by rememberSaveable(sessionId, activeModel?.id) { mutableStateOf(false) }
    if (showReasoning && activeModel != null) {
        ChatReasoningSheet(
            selected = activeModel.reasoningChoice(),
            onSelect = { choice ->
                showReasoning = false
                onUpdateReasoning(choice.mode, choice.effort)
            },
            onDismiss = { showReasoning = false },
        )
    }

    val protocol = activeModel.chatToolProtocol()
    val restricted = protocol == ChatToolProtocol.PURE || protocol == ChatToolProtocol.DISABLED
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val scale = LocalDensity.current.fontScale.coerceAtLeast(1f)
        val showToolsLabel = maxWidth >= (if (activeModel == null) 200.dp else 248.dp) + 40.dp * scale
        val showReasoningLabel = maxWidth >= 240.dp + 132.dp * scale
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Row(
                modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                AttachMenu(sessionId, hasAttachments, pickAttachment, onOpenSkillsMcp)
                ComposerAction(
                    icon = if (restricted) RuntimeIconName.Alert else RuntimeIconName.Wrench,
                    title = stringResource(R.string.chat_menu_capabilities_short),
                    state = stringResource(protocol.label),
                    caption = if (showToolsLabel) stringResource(
                        if (restricted) R.string.chat_tools_off else R.string.chat_tools,
                    ) else null,
                    onClick = onOpenSkillsMcp,
                )
                if (activeModel != null) {
                    val effort = stringResource(activeModel.reasoningChoice().label)
                    ComposerAction(
                        icon = RuntimeIconName.Sparkles,
                        title = stringResource(R.string.chat_reasoning_effort),
                        state = effort,
                        caption = if (showReasoningLabel) effort else null,
                        onClick = { showReasoning = true },
                    )
                }
            }
            ContextUsageRing(contextUsage)
            SendOrStop(running, canSend, sendMode, onSend, onStop)
        }
    }
}

@Composable
private fun ComposerAction(
    icon: RuntimeIconName,
    title: String,
    state: String,
    caption: String?,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    if (caption == null) {
        RuntimeIconButton(
            onClick = onClick,
            contentDescription = title,
            modifier = Modifier.size(48.dp).semantics { stateDescription = state },
        ) {
            RuntimeIcon(icon, Modifier.size(20.dp), tint = colors.onSurfaceVariant)
        }
    } else {
        RuntimeTextButton(
            onClick = onClick,
            modifier = Modifier.heightIn(min = 48.dp).widthIn(min = 48.dp).semantics {
                contentDescription = title
                stateDescription = state
            },
            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 6.dp),
        ) {
            RuntimeIcon(icon, Modifier.size(18.dp), tint = colors.primary)
            Text(
                caption,
                modifier = Modifier.padding(start = 6.dp),
                style = MaterialTheme.typography.labelLarge,
                color = colors.onSurface,
            )
        }
    }
}

@Composable
private fun AttachMenu(
    sessionId: String,
    hasAttachments: Boolean,
    pick: ((Boolean) -> Unit)?,
    onOpenSkillsMcp: () -> Unit,
) {
    var expanded by rememberSaveable(sessionId) { mutableStateOf(false) }
    val colors = MaterialTheme.colorScheme
    Box {
        RuntimeIconButton(
            onClick = { expanded = true },
            contentDescription = stringResource(R.string.chat_add_attachment),
            modifier = Modifier.size(48.dp),
        ) {
            RuntimeIcon(
                RuntimeIconName.Plus, Modifier.size(22.dp),
                tint = if (hasAttachments) colors.primary else colors.onSurfaceVariant,
            )
        }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            DropdownMenuItem(
                enabled = pick != null,
                text = { Text(stringResource(R.string.chat_send_image)) },
                leadingIcon = { RuntimeIcon(RuntimeIconName.Image, Modifier.size(20.dp)) },
                onClick = { expanded = false; pick?.invoke(true) },
            )
            DropdownMenuItem(
                enabled = pick != null,
                text = { Text(stringResource(R.string.chat_send_file)) },
                leadingIcon = { RuntimeIcon(RuntimeIconName.Document, Modifier.size(20.dp)) },
                onClick = { expanded = false; pick?.invoke(false) },
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.chat_menu_capabilities_short)) },
                leadingIcon = { RuntimeIcon(RuntimeIconName.Wrench, Modifier.size(20.dp)) },
                onClick = { expanded = false; onOpenSkillsMcp() },
            )
        }
    }
}

@Composable
private fun SendOrStop(
    running: Boolean,
    canSend: Boolean,
    sendMode: ComposerSendMode,
    onSend: () -> Unit,
    onStop: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val stop = running && !canSend
    val (background, foreground) = when {
        stop -> colors.error to colors.onError
        !canSend -> colors.surfaceContainerHighest to colors.onSurfaceVariant
        running && sendMode == ComposerSendMode.NEXT_RUN -> colors.secondary to colors.onSecondary
        running -> colors.tertiary to colors.onTertiary
        else -> colors.primary to colors.onPrimary
    }
    val action = when {
        stop -> R.string.chat_stop_generation
        running && sendMode == ComposerSendMode.NEXT_RUN -> R.string.chat_send_next
        running -> R.string.chat_send_steer
        else -> R.string.chat_send
    }
    RuntimeIconButton(
        onClick = if (stop) onStop else onSend,
        enabled = canSend || stop,
        contentDescription = stringResource(action),
        modifier = Modifier.size(48.dp),
    ) {
        Surface(shape = CircleShape, color = background, modifier = Modifier.size(38.dp)) {
            Box(contentAlignment = Alignment.Center) {
                RuntimeIcon(
                    if (stop) RuntimeIconName.Stop else RuntimeIconName.ArrowUp,
                    Modifier.size(if (stop) 17.dp else 21.dp),
                    tint = foreground,
                )
            }
        }
    }
}
