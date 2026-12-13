package top.wkbin.tianxuan.ui.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.model.DoctorReport
import top.wkbin.tianxuan.core.model.InstalledDistro
import top.wkbin.tianxuan.core.model.RepairProgress
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.feature.home.R
import top.wkbin.tianxuan.runtime.webchat.WebChatServerStatus
import top.wkbin.tianxuan.ui.components.MainDestination
import top.wkbin.tianxuan.ui.components.RuntimeBottomBar
import top.wkbin.tianxuan.ui.components.RuntimeCircularProgressIndicator
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconButton
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTopBar
import top.wkbin.tianxuan.ui.components.isLiquidGlassThemeActive
import top.wkbin.tianxuan.ui.components.liquidGlassContent
import top.wkbin.tianxuan.ui.components.rememberWidthClass

internal data class HomeSnapshot(
    val state: RuntimeState,
    val metrics: SystemResourceMetrics,
    val doctorReport: DoctorReport?,
    val isCheckingDoctor: Boolean,
    val repairProgress: RepairProgress?,
    val isRepairing: Boolean,
    val installedDistros: List<InstalledDistro>,
    val activeDistroId: String,
    val switchingDistro: Boolean,
    val modeStatus: ExecutionModeStatus,
    val webChatStatus: WebChatServerStatus,
)

internal data class HomeActions(
    val onNavigate: (MainDestination) -> Unit,
    val onOpenStarGate: ((String) -> Unit)?,
    val onOpenTerminal: () -> Unit,
    val onOpenToolCenter: () -> Unit,
    val onRefresh: () -> Unit,
    val onSwitchDistro: (String) -> Unit,
    val onInitialize: () -> Unit,
    val onCancel: () -> Unit,
    val onToggleWebChat: (Boolean) -> Unit,
    val onStartAutoRepair: () -> Unit,
    val onCancelRepair: () -> Unit,
    val onRequestAllFilesAccess: () -> Unit,
)

/** Stateful work stays in HomeScreen. This same screen is used by the native rendering tests. */
@Composable
internal fun HomeDashboard(snapshot: HomeSnapshot, actions: HomeActions) {
    val glass = isLiquidGlassThemeActive()
    val floatingNav = glass && !rememberWidthClass().usesPermanentNav
    val ready = snapshot.state is RuntimeState.Ready
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val shortTitle = maxWidth / LocalDensity.current.fontScale.coerceAtLeast(1f) < 280.dp
                RuntimeTopBar(
                    title = stringResource(if (shortTitle) R.string.home_dashboard_brand else R.string.home_dashboard_title),
                    statusText = if (snapshot.webChatStatus.isRunning) stringResource(R.string.home_webchat_active) else null,
                    actions = {
                        RuntimeIconButton(
                            onClick = actions.onRefresh,
                            enabled = !snapshot.isCheckingDoctor,
                            contentDescription = stringResource(R.string.home_refresh),
                        ) {
                            if (snapshot.isCheckingDoctor) {
                                RuntimeCircularProgressIndicator(
                                    modifier = Modifier.size(18.dp),
                                    strokeWidth = 2.dp,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                            } else {
                                RuntimeIcon(RuntimeIconName.Refresh, Modifier.size(20.dp), MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    },
                )
            }
        },
        bottomBar = { if (!glass) RuntimeBottomBar(MainDestination.Home, actions.onNavigate) },
    ) { padding ->
        // Focus and touch scrolling must use the unobscured viewport, not the area behind
        // the bottom bar. The floating pill is 64dp high with 8dp of space on either side.
        val bottomInset = if (floatingNav) {
            80.dp + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
        } else {
            padding.calculateBottomPadding()
        }
        Column(
            modifier = Modifier.fillMaxSize().liquidGlassContent()
                .padding(top = padding.calculateTopPadding(), bottom = bottomInset)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(top = 8.dp, bottom = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            Column(Modifier.widthIn(max = 1160.dp).fillMaxWidth()) {
                StarGateCard(
                    terminalReady = ready && !snapshot.switchingDistro,
                    onNavigate = actions.onNavigate,
                    onOpenTerminal = actions.onOpenTerminal,
                    onOpenStarGate = actions.onOpenStarGate,
                )
            }
            HomeSections(
                runtime = {
                    RuntimeEngineStatusCard(
                        state = snapshot.state,
                        metrics = snapshot.metrics,
                        installedDistros = snapshot.installedDistros,
                        activeDistroId = snapshot.activeDistroId,
                        switchingDistro = snapshot.switchingDistro,
                        modeStatus = snapshot.modeStatus,
                        onSwitchDistro = actions.onSwitchDistro,
                        onInitialize = actions.onInitialize,
                        onCancel = actions.onCancel,
                        onOpenTerminal = actions.onOpenTerminal,
                        onOpenModeSettings = { actions.onNavigate(MainDestination.Settings) },
                    )
                    EnvironmentDoctorCard(
                        // Do not carry a green check into a stopped or switching sandbox.
                        report = snapshot.doctorReport?.takeUnless {
                            it.isAllHealthy && (!ready || snapshot.switchingDistro)
                        },
                        isChecking = snapshot.isCheckingDoctor,
                        isRepairing = snapshot.isRepairing,
                        repairProgress = snapshot.repairProgress,
                        runtimeReady = ready && !snapshot.switchingDistro,
                        onStartAutoRepair = actions.onStartAutoRepair,
                        onCancelRepair = actions.onCancelRepair,
                        onRequestAllFilesAccess = actions.onRequestAllFilesAccess,
                        onOpenToolCenter = actions.onOpenToolCenter,
                    )
                },
                device = {
                    WebChatDashboardCard(status = snapshot.webChatStatus, onToggle = actions.onToggleWebChat)
                    HomeResourceCards(snapshot.metrics)
                    SystemSpecsCard(metrics = snapshot.metrics, modeStatus = snapshot.modeStatus)
                },
            )
        }
    }
}

/** Scale against the post-rail pane. Place (don't recompose) both sections on window resizing:
 * disclosure, focus and in-progress repair controls keep their identity across the breakpoint. */
@Composable
internal fun HomeSections(runtime: @Composable () -> Unit, device: @Composable () -> Unit) {
    Layout(
        modifier = Modifier.widthIn(max = 1160.dp).fillMaxWidth(),
        content = {
            HomeSection(R.string.home_gate_mode, runtime)
            HomeSection(R.string.home_gate_overview, device)
        },
    ) { children, constraints ->
        val width = constraints.maxWidth
        val gap = 16.dp.roundToPx()
        val split = width.toDp() / fontScale.coerceAtLeast(1f) >= 736.dp
        val left = if (split) ((width - gap) * 0.54f).toInt() else width
        val right = if (split) width - gap - left else width
        val runtimePanel = children.first().measure(Constraints.fixedWidth(left))
        val devicePanel = children.last().measure(Constraints.fixedWidth(right))
        val height = if (split) maxOf(runtimePanel.height, devicePanel.height) else runtimePanel.height + gap + devicePanel.height
        layout(width, height) {
            runtimePanel.placeRelative(0, 0)
            if (split) devicePanel.placeRelative(left + gap, 0)
            else devicePanel.placeRelative(0, runtimePanel.height + gap)
        }
    }
}

@Composable
private fun HomeSection(titleRes: Int, content: @Composable () -> Unit) {
    Column(
        modifier = Modifier.fillMaxWidth().semantics { isTraversalGroup = true },
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            text = stringResource(titleRes),
            modifier = Modifier.padding(horizontal = 4.dp).semantics { heading() },
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        content()
    }
}
