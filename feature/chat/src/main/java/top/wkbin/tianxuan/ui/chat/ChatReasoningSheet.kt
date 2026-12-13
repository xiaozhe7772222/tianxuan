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
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.database.AiModelEntity
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconButton
import top.wkbin.tianxuan.ui.components.RuntimeIconName

internal enum class ReasoningChoice(val mode: String?, val effort: String?, val label: Int, val description: Int) {
    AUTO(null, null, R.string.chat_depth_auto, R.string.chat_depth_auto_description),
    OFF("disabled", null, R.string.chat_depth_off, R.string.chat_reasoning_disabled_description),
    LIGHT("enabled", "low", R.string.chat_depth_light, R.string.chat_reasoning_low_description),
    MEDIUM("enabled", "medium", R.string.chat_depth_medium, R.string.chat_reasoning_medium_description),
    DEEP("enabled", "high", R.string.chat_depth_deep, R.string.chat_reasoning_high_description),
    EXTREME("enabled", "max", R.string.chat_depth_extreme, R.string.chat_reasoning_extreme_description),
}

internal fun AiModelEntity.reasoningChoice(): ReasoningChoice = when (reasoningMode?.lowercase()) {
    "disabled" -> ReasoningChoice.OFF
    "enabled" -> when (reasoningEffort?.lowercase()) {
        "low" -> ReasoningChoice.LIGHT
        "high" -> ReasoningChoice.DEEP
        "extreme", "max" -> ReasoningChoice.EXTREME
        else -> ReasoningChoice.MEDIUM
    }
    else -> ReasoningChoice.AUTO
}

/** A selectable, scrollable list instead of five fixed-width labels clipped over the IME. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ChatReasoningSheet(
    selected: ReasoningChoice,
    onSelect: (ReasoningChoice) -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    PlainBackdropModalBottomSheet(onDismissRequest = onDismiss) {
        LazyColumn(
            modifier = Modifier.fillMaxWidth().selectableGroup(),
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            item("title") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stringResource(R.string.chat_reasoning_effort),
                        modifier = Modifier.weight(1f).semantics { heading() },
                        style = MaterialTheme.typography.titleLarge,
                    )
                    RuntimeIconButton(onClick = onDismiss, contentDescription = stringResource(R.string.chat_close)) {
                        RuntimeIcon(RuntimeIconName.Close, Modifier.size(20.dp))
                    }
                }
            }
            item("hint") {
                Text(
                    stringResource(R.string.chat_reasoning_model_support_notice),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurfaceVariant,
                )
            }
            items(ReasoningChoice.entries, key = { it.name }) { choice ->
                val active = choice == selected
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp))
                        .selectable(selected = active, role = Role.RadioButton, onClick = { onSelect(choice) })
                        .heightIn(min = 52.dp)
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(
                            stringResource(choice.label),
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
                            color = if (active) colors.primary else colors.onSurface,
                        )
                        Text(
                            stringResource(choice.description),
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.onSurfaceVariant,
                        )
                    }
                    if (active) RuntimeIcon(RuntimeIconName.Check, Modifier.size(22.dp), colors.primary)
                }
            }
        }
    }
}
