package top.wkbin.tianxuan.ui.home

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.model.DoctorCategory
import top.wkbin.tianxuan.core.model.DoctorItem
import top.wkbin.tianxuan.core.model.DoctorReport
import top.wkbin.tianxuan.core.model.DoctorStatus
import top.wkbin.tianxuan.core.model.ExecutionMode
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.runtime.webchat.WebChatServerStatus
import top.wkbin.tianxuan.ui.components.MainDestination

/**
 * Compose may rebuild a short label’s semantics paragraph using the wider parent constraints.
 * Check the actual lines, not the reconstructed paragraph width. Allow pixel rounding only.
 */
internal fun assertHomeLabelFits(label: String, layout: TextLayoutResult) {
    assertEquals(label, layout.layoutInput.text.text)
    assertEquals(label, label.length, layout.getLineEnd(layout.lineCount - 1))
    assertFalse("Height overflow: " + label, layout.didOverflowHeight)
    repeat(layout.lineCount) { line ->
        assertFalse("Ellipsis: " + label, layout.isLineEllipsized(line))
        val width = layout.getLineRight(line) - layout.getLineLeft(line)
        assertTrue("Line too wide: $label ($width vs ${layout.size.width})", width <= layout.size.width + 1f)
        assertTrue("Line below label: " + label, layout.getLineBottom(line) <= layout.size.height + 1f)
    }
}

/** The actual screen, with synthetic readings. No service or sandbox is launched in this test. */
internal fun sampleHome() = HomeSnapshot(
    state = RuntimeState.Ready,
    metrics = SystemResourceMetrics(
        memoryUsedMb = 3584, memoryTotalMb = 8192, memoryUsagePercent = 43,
        appHeapUsedMb = 95, storageUsedGb = 43.5, storageTotalGb = 128.0,
        storageUsagePercent = 34, cpuArch = "arm64-v8a", uptimeFormatted = "16:22",
    ),
    doctorReport = DoctorReport(
        items = listOf(DoctorItem("test", DoctorCategory.SANDBOX, "Linux", DoctorStatus.HEALTHY, "OK")),
        healthyCount = 1,
    ),
    isCheckingDoctor = false, repairProgress = null, isRepairing = false,
    installedDistros = emptyList(), activeDistroId = "ubuntu", switchingDistro = false,
    modeStatus = ExecutionModeStatus(), webChatStatus = WebChatServerStatus(),
)

internal fun sampleHomeActions(events: MutableList<String>, extended: Boolean = true) = HomeActions(
    onNavigate = { events += it.name },
    onOpenStarGate = if (extended) ({ gate: String -> events += gate }) else null,
    onOpenTerminal = { events += "open-terminal" },
    onOpenToolCenter = { events += "tools" },
    onRefresh = { events += "refresh" },
    onSwitchDistro = { events += it },
    onInitialize = { events += "initialize" },
    onCancel = { events += "cancel" },
    onToggleWebChat = { events += "share" },
    onStartAutoRepair = { events += "repair" },
    onCancelRepair = { events += "cancel-repair" },
    onRequestAllFilesAccess = { events += "permission" },
)

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "zh-rCN-w1000dp-h850dp")
class HomeLaunchTest {
    @get:Rule val compose = createComposeRule()
    private var snapshot by mutableStateOf(sampleHome())
    private var width by mutableStateOf(1000.dp)
    private val events = mutableListOf<String>()

    private fun show(fontScale: Float = 1f, dark: Boolean = true, extended: Boolean = true) {
        val actions = sampleHomeActions(events, extended)
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale)) {
                MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
                    Box(Modifier.width(width).fillMaxSize()) {
                        HomeDashboard(snapshot, actions)
                    }
                }
            }
        }
    }

    private fun action(label: String) = compose.onNode(
        hasText(label) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button),
    ).assertHasClickAction().assertWidthIsAtLeast(48.dp).assertHeightIsAtLeast(48.dp)

    private fun noOverflow(label: String) {
        val results = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText(label, useUnmergedTree = true)
            .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(results) }
        assertHomeLabelFits(label, results.single())
    }

    @Test
    fun tabletOpensExactlySevenExistingDestinationsWithoutAnyAutomaticStart() {
        show()
        compose.onNodeWithText("常用工具").assertDoesNotExist()
        val labels = listOf("打开对话", "打开工作区", "终端", "工作流", "Git 版本管理", "浏览器", "设置")
        assertTrue(events.isEmpty())
        labels.forEach {
            val node = action(it).assertIsDisplayed()
            assertEquals(Role.Button, node.fetchSemanticsNode().config[SemanticsProperties.Role])
            noOverflow(it)
            node.performClick()
        }
        assertEquals(listOf("agent", "workspace", "terminal", "workflow", "git", "browser", "settings"), events)
    }

    @Test @Config(qualifiers = "zh-rCN-w360dp-h760dp")
    fun compactStartsWithRealActionsThenRevealsOnlySecondaryDestinations() {
        show(dark = false)
        action("打开对话").assertIsDisplayed().performClick()
        action("打开工作区").assertIsDisplayed().performClick()
        val shelf = action("常用工具")
        assertEquals("已收起", shelf.fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        compose.onNodeWithText("工作流").assertDoesNotExist()
        shelf.performClick()
        assertEquals("已展开", shelf.fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        action("工作流").performScrollTo().performClick()
        shelf.performScrollTo().performClick()
        compose.onNodeWithText("工作流").assertDoesNotExist()
        assertEquals(listOf("agent", "workspace", "workflow"), events)
    }

    @Test @Config(qualifiers = "en-rUS-w320dp-h640dp")
    fun doubleFontNarrowEnglishDoesNotClipOrLoseTools() {
        show(fontScale = 2f)
        listOf("TianXuan", "Seven gates", "Open chat", "Open workspace").forEach(::noOverflow)
        action("Open chat").performScrollTo().assertIsDisplayed().performClick()
        action("Open workspace").performScrollTo().assertIsDisplayed().performClick()
        action("Tools").performScrollTo().performClick()
        listOf("Terminal", "Workflows", "Git", "Browser", "Settings").forEach {
            noOverflow(it)
            action(it).performScrollTo().assertIsDisplayed().performClick()
        }
        assertEquals(listOf("agent", "workspace", "terminal", "workflow", "git", "browser", "settings"), events)
    }

    @Test @Config(qualifiers = "en-rUS-w320dp-h640dp")
    fun largeRuntimeLabelsFitAndBothModeReadoutsFollowTheSameState() {
        snapshot = snapshot.copy(
            metrics = snapshot.metrics.copy(activeProcessCount = 1, uptimeFormatted = "123:45:56"),
        )
        show(fontScale = 2f, dark = false)
        val title = "Current mode · PRoot"
        listOf(title, "Userspace Linux, no root required", "1 background task", "App uptime: 123:45:56")
            .forEach(::noOverflow)
        action(title).performScrollTo().assertIsDisplayed().performTouchInput { click() }
        val details = action("Environment details").performScrollTo()
        assertEquals("Collapsed", details.fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        details.performTouchInput { click() }
        assertEquals("Expanded", details.fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        listOf("Environment details", "Guest OS distribution", snapshot.metrics.engineVersion, "PRoot · Active")
            .forEach(::noOverflow)
        fun update(status: ExecutionModeStatus) = compose.runOnIdle { snapshot = snapshot.copy(modeStatus = status) }
        update(ExecutionModeStatus(active = false, checking = true))
        listOf("Checking", "PRoot · Checking").forEach(::noOverflow)
        update(ExecutionModeStatus(preferredMode = ExecutionMode.ROOT, active = false, degraded = true, reason = "Access revoked"))
        listOf("Degraded", "Preferred Root unavailable: Access revoked", "PRoot · Degraded").forEach(::noOverflow)
        compose.onNodeWithText("PRoot · Inactive").assertDoesNotExist()
        update(ExecutionModeStatus(mode = ExecutionMode.SHIZUKU, active = false))
        listOf("Inactive", "Shizuku · Inactive").forEach(::noOverflow)
        assertEquals(listOf(MainDestination.Settings.name), events)
    }

    @Test @Config(qualifiers = "zh-rCN-w320dp-h640dp")
    fun compactHostNeverOffersUnmappedToolsOrAutoInitializesLinux() {
        snapshot = snapshot.copy(state = RuntimeState.NotInitialized, doctorReport = null)
        show(fontScale = 1.2f, extended = false)
        action("打开对话").performClick()
        action("打开工作区").performClick()
        action("常用工具").performClick()
        compose.onNodeWithText("终端未就绪").performScrollTo().assertIsNotEnabled().performTouchInput { click() }
        compose.onNodeWithText("工作流").assertDoesNotExist()
        compose.onNodeWithText("浏览器").assertDoesNotExist()
        compose.onNodeWithText("Git 版本管理").assertDoesNotExist()
        action("设置").performClick()
        assertEquals(listOf(MainDestination.Agent.name, MainDestination.Workspace.name, MainDestination.Settings.name), events)
    }

    @Test
    fun terminalStaysGatedDuringDistroSwitchAndSandboxFailure() {
        snapshot = snapshot.copy(switchingDistro = true)
        show()
        compose.onNodeWithText("终端未就绪").performScrollTo().assertIsNotEnabled().performTouchInput { click() }
        compose.onNodeWithText("打开天玑终端").assertIsNotEnabled()
        compose.onNodeWithText("Linux 沙箱已就绪").assertDoesNotExist()
        compose.onNodeWithText("本次体检全部通过").assertDoesNotExist()
        compose.runOnIdle { snapshot = snapshot.copy(state = RuntimeState.Error(Exception("test")), switchingDistro = false) }
        compose.onNodeWithText("终端未就绪").performScrollTo().assertIsNotEnabled().performTouchInput { click() }
        compose.onNodeWithText("本次体检全部通过").assertDoesNotExist()
        compose.onNodeWithText("重试初始化").performScrollTo().performClick()
        assertEquals(listOf("initialize"), events)
    }

    @Test
    fun postRailResizePreservesExpandedSpecsAndMovesPanelsInsteadOfDuplicatingThem() {
        show()
        val runtime = compose.onNodeWithText("运行环境")
        val device = compose.onNodeWithText("设备与协作")
        assertTrue(device.fetchSemanticsNode().positionInRoot.x > runtime.fetchSemanticsNode().positionInRoot.x)
        compose.onNodeWithText("环境与规格详情").performScrollTo().performClick()
        compose.onNodeWithText("沙箱运行引擎").assertExists()
        compose.runOnIdle { width = 380.dp }
        assertTrue(device.fetchSemanticsNode().positionInRoot.y > runtime.fetchSemanticsNode().positionInRoot.y)
        compose.onNodeWithText("沙箱运行引擎").performScrollTo().assertIsDisplayed()
        assertTrue(events.isEmpty())
    }

    @Test
    fun largeTextChoosesOneSectionColumnEvenInATabletWindow() {
        show(fontScale = 2f)
        val runtime = compose.onNodeWithText("运行环境").fetchSemanticsNode().positionInRoot
        val device = compose.onNodeWithText("设备与协作").fetchSemanticsNode().positionInRoot
        assertTrue(device.y > runtime.y)
        assertEquals(runtime.x, device.x, 0.5f)
        action("常用工具").performScrollTo().assertIsDisplayed()
    }
}
