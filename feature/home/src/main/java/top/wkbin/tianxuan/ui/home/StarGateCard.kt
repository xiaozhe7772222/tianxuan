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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.common.astronomy.BeiDou
import top.wkbin.tianxuan.feature.home.R
import top.wkbin.tianxuan.ui.components.MainDestination
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTextButton
import top.wkbin.tianxuan.ui.components.TianXuanDipperMark

private val directGates = listOf(BeiDou.TIAN_SHU, BeiDou.TIAN_XUAN, BeiDou.TIAN_JI, BeiDou.YAO_GUANG)

/** Keep runtime state in the first viewport. A single disclosure opens all reachable gates. */
@Composable
internal fun StarGateCard(
    terminalReady: Boolean,
    onNavigate: (MainDestination) -> Unit,
    onOpenTerminal: () -> Unit,
    onOpenStarGate: ((String) -> Unit)?,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    val gates = if (onOpenStarGate == null) directGates else BeiDou.entries
    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(0.dp),
        borderColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.22f),
    ) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            // The actual pane can be much narrower than the tablet window or its nav rail.
            val available = (maxWidth - 24.dp) / LocalDensity.current.fontScale.coerceAtLeast(1f)
            Column {
                ChartHeader(
                    fullChart = onOpenStarGate != null,
                    expanded = expanded,
                    available = available,
                    onToggle = { expanded = !expanded },
                )
                if (expanded) {
                    Column(
                        modifier = Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        for (stars in gateRows(gates, available)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                for (star in stars) {
                                    GateButton(
                                        star = star,
                                        enabled = star != BeiDou.TIAN_JI || terminalReady,
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        if (onOpenStarGate != null) {
                                            onOpenStarGate(star.gateKey)
                                        } else {
                                            when (star) {
                                                BeiDou.TIAN_SHU -> onNavigate(MainDestination.Agent)
                                                BeiDou.TIAN_XUAN -> onNavigate(MainDestination.Workspace)
                                                BeiDou.TIAN_JI -> onOpenTerminal()
                                                BeiDou.YAO_GUANG -> onNavigate(MainDestination.Settings)
                                                else -> Unit // Never offered without the extended host.
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun gateRows(gates: List<BeiDou>, available: Dp): List<List<BeiDou>> = when {
    available >= 1180.dp -> listOf(gates)
    available >= 560.dp -> gates.chunked(4) // Bowl and handle.
    available < 264.dp -> gates.chunked(1)
    gates.size == 4 -> gates.chunked(2)
    // The project picker has the longest label. Give it a whole row on phones.
    else -> gates.take(4).chunked(2) + listOf(listOf(BeiDou.YU_HENG), gates.takeLast(2))
}

@Composable
private fun ChartHeader(fullChart: Boolean, expanded: Boolean, available: Dp, onToggle: () -> Unit) {
    val status = stringResource(if (expanded) R.string.home_dipper_expanded else R.string.home_dipper_collapsed)
    RuntimeTextButton(
        onClick = onToggle,
        modifier = Modifier.fillMaxWidth().heightIn(min = 64.dp).semantics {
            role = Role.Button
            stateDescription = status
        },
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (available >= 210.dp) {
                val width = when {
                    available >= 560.dp -> 124.dp
                    available >= 284.dp -> 104.dp
                    else -> 68.dp
                }
                TianXuanDipperMark(Modifier.size(width, width * 0.46f))
            }
            Column(Modifier.weight(1f)) {
                Text(
                    stringResource(if (fullChart) R.string.home_dipper_title else R.string.home_dipper_shortcuts),
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    stringResource(if (expanded) R.string.home_dipper_close else R.string.home_dipper_open),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            RuntimeIcon(if (expanded) RuntimeIconName.ChevronUp else RuntimeIconName.ChevronDown, Modifier.size(20.dp))
        }
    }
}

private data class GateLabel(val titleRes: Int, val actionRes: Int, val icon: RuntimeIconName)

private fun BeiDou.label(enabled: Boolean) = when (this) {
    BeiDou.TIAN_SHU -> GateLabel(MainDestination.Agent.labelRes, R.string.home_gate_agent, RuntimeIconName.Chat)
    BeiDou.TIAN_XUAN -> GateLabel(MainDestination.Workspace.labelRes, R.string.home_gate_workspace, RuntimeIconName.Workspace)
    BeiDou.TIAN_JI -> GateLabel(
        R.string.home_star_terminal,
        if (enabled) R.string.home_gate_terminal else R.string.home_gate_terminal_unavailable,
        RuntimeIconName.Terminal,
    )
    BeiDou.TIAN_QUAN -> GateLabel(R.string.home_star_workflow, R.string.home_gate_workflow, RuntimeIconName.Hub)
    BeiDou.YU_HENG -> GateLabel(R.string.home_star_git, R.string.home_gate_git, RuntimeIconName.GitBranch)
    BeiDou.KAI_YANG -> GateLabel(R.string.home_star_browser, R.string.home_gate_browser, RuntimeIconName.Globe)
    BeiDou.YAO_GUANG -> GateLabel(MainDestination.Settings.labelRes, R.string.home_gate_settings, RuntimeIconName.Settings)
}

@Composable
private fun GateButton(star: BeiDou, enabled: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val label = star.label(enabled)
    val colors = MaterialTheme.colorScheme
    RuntimeTextButton(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.heightIn(min = 52.dp).semantics { role = Role.Button },
        shape = RoundedCornerShape(12.dp),
        colors = ButtonDefaults.textButtonColors(
            containerColor = colors.surfaceContainerHigh,
            contentColor = colors.onSurface,
            disabledContainerColor = colors.surfaceContainer,
            disabledContentColor = colors.onSurfaceVariant,
        ),
        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            RuntimeIcon(label.icon, Modifier.size(18.dp), tint = if (enabled) colors.primary else colors.outline)
            Column(Modifier.weight(1f)) {
                Text(
                    stringResource(label.titleRes),
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    stringResource(label.actionRes),
                    style = MaterialTheme.typography.labelSmall,
                    color = colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
