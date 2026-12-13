package top.wkbin.tianxuan.ui.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.common.astronomy.BeiDou
import top.wkbin.tianxuan.feature.home.R
import top.wkbin.tianxuan.ui.components.MainDestination
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

private data class Tool(val star: BeiDou, val label: Int, val alias: Int, val icon: RuntimeIconName)

private val tools = listOf(
    Tool(BeiDou.TIAN_JI, R.string.home_gate_terminal, R.string.home_star_terminal, RuntimeIconName.Terminal),
    Tool(BeiDou.TIAN_QUAN, R.string.home_gate_workflow, R.string.home_star_workflow, RuntimeIconName.Hub),
    Tool(BeiDou.YU_HENG, R.string.home_gate_git, R.string.home_star_git, RuntimeIconName.GitBranch),
    Tool(BeiDou.KAI_YANG, R.string.home_gate_browser, R.string.home_star_browser, RuntimeIconName.Globe),
    Tool(BeiDou.YAO_GUANG, R.string.home_gate_settings, MainDestination.Settings.labelRes, RuntimeIconName.Settings),
)

private val directTools = listOf(tools.first(), tools.last())

/** No tiny touches or hidden horizontal scrolling. Show a flat shelf, or a disclosure on phones. */
@Composable
internal fun ToolShelf(terminalReady: Boolean, fullChart: Boolean, open: (BeiDou) -> Unit) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    val items = if (fullChart) tools else directTools
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val usable = maxWidth / LocalDensity.current.fontScale.coerceAtLeast(1f)
        if (usable >= if (fullChart) 586.dp else 288.dp) {
            Row(modifier = Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 6.dp)) {
                for (item in items) {
                    ToolButton(item, terminalReady, inline = true, modifier = Modifier.weight(1f), open = open)
                }
            }
        } else {
            Column(Modifier.fillMaxWidth()) {
                ShelfDisclosure(fullChart, expanded) { expanded = !expanded }
                if (expanded) {
                    for (item in items) {
                        HorizontalDivider(
                            modifier = Modifier.padding(horizontal = 16.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.48f),
                        )
                        ToolButton(item, terminalReady, inline = false, modifier = Modifier.fillMaxWidth(), open = open)
                    }
                }
            }
        }
    }
}

@Composable
private fun ShelfDisclosure(fullChart: Boolean, expanded: Boolean, toggle: () -> Unit) {
    val status = stringResource(if (expanded) R.string.home_dipper_expanded else R.string.home_dipper_collapsed)
    val action = stringResource(if (expanded) R.string.home_dipper_close else R.string.home_dipper_open)
    val colors = MaterialTheme.colorScheme
    RuntimeTextButton(
        onClick = toggle,
        modifier = Modifier.fillMaxWidth().heightIn(min = 58.dp).semantics {
            role = Role.Button
            stateDescription = status
            onClick(label = action, action = null)
        },
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
        shape = RoundedCornerShape(0.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            RuntimeIcon(RuntimeIconName.NavDashboard, Modifier.size(20.dp), tint = colors.onSurfaceVariant)
            Column(Modifier.weight(1f)) {
                Text(
                    text = stringResource(R.string.home_gate_tools),
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.onSurface,
                )
                if (!expanded) {
                    Text(
                        text = stringResource(if (fullChart) R.string.home_gate_hint else R.string.home_gate_hint_basic),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.onSurfaceVariant,
                    )
                }
            }
            RuntimeIcon(
                if (expanded) RuntimeIconName.ChevronUp else RuntimeIconName.ChevronDown,
                Modifier.size(18.dp),
                tint = colors.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun ToolButton(
    item: Tool,
    terminalReady: Boolean,
    inline: Boolean,
    modifier: Modifier,
    open: (BeiDou) -> Unit,
) {
    val enabled = item.star != BeiDou.TIAN_JI || terminalReady
    val colors = MaterialTheme.colorScheme
    val label = if (enabled) item.label else R.string.home_gate_terminal_unavailable
    val hint = if (item.star == BeiDou.YU_HENG) stringResource(R.string.home_gate_git_hint) else null
    RuntimeTextButton(
        onClick = { if (enabled) open(item.star) },
        enabled = enabled,
        modifier = modifier.heightIn(min = 52.dp).semantics {
            role = Role.Button
            if (hint != null) onClick(label = hint, action = null)
        },
        colors = ButtonDefaults.textButtonColors(
            contentColor = colors.onSurface,
            disabledContentColor = colors.onSurfaceVariant,
        ),
        contentPadding = PaddingValues(horizontal = if (inline) 6.dp else 16.dp, vertical = 8.dp),
        shape = RoundedCornerShape(12.dp),
    ) {
        Row(
            modifier = if (inline) Modifier else Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (inline) 8.dp else 12.dp),
        ) {
            RuntimeIcon(item.icon, Modifier.size(20.dp), tint = if (enabled) colors.primary else colors.onSurfaceVariant)
            Column(Modifier.weight(1f, fill = !inline)) {
                Text(
                    text = stringResource(label),
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = stringResource(item.alias),
                    style = MaterialTheme.typography.labelSmall,
                    color = colors.onSurfaceVariant,
                )
            }
            if (!inline && enabled) {
                RuntimeIcon(RuntimeIconName.ChevronRight, Modifier.size(16.dp), tint = colors.onSurfaceVariant)
            }
        }
    }
}
