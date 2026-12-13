package top.wkbin.tianxuan.ui.navigation

import android.content.res.Configuration
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.ui.components.NAV_ITEM_TEST_TAG
import top.wkbin.tianxuan.ui.components.MainDestination
import top.wkbin.tianxuan.ui.components.RuntimeBottomBar
import top.wkbin.tianxuan.ui.components.TianXuanWidthClass
import top.wkbin.tianxuan.ui.components.navigationTitle
import top.wkbin.tianxuan.ui.theme.LocalLiquidGlassBackdrop

/**
 * 自适应外壳的渲染测试。
 *
 * 只测纯函数（宽度分型）不够：那只证明判定对，证明不了「判定结果真的改变了
 * 渲染结构」。宽屏下若侧栏没被渲染，函数测试全绿而用户仍看到底栏——这正是
 * 平板改造最容易漏的一环，故此处断言实际渲染出的节点。
 *
 * 用 testTag 计数而非中文文案：文案会随星象体系调整而变，
 * 拿「星图/天枢」写死断言，改名后测试会因无关原因失败。
 *
 * 用 [RobolectricTestRunner] 而非 AndroidJUnit4：本项目 daemon 用 JDK 25，
 * AndroidJUnit4 的初始化路径在本机JRE 上会抛
 * 「Failed to interact with raw FileDescriptor internals」。sdk 固定 34，
 * 与仓库里其他 Robolectric 测试一致，避免跨版本行为漂移。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AdaptiveAppShellTest {

    @get:Rule
    val compose = createComposeRule()

    private fun shell(widthClass: TianXuanWidthClass) {
        compose.setContent {
            AdaptiveAppShell(
                selected = MainDestination.Home,
                onNavigate = {},
                widthClass = widthClass,
            ) { paneModifier ->
                Box(paneModifier.testTag(TAG_CONTENT)) { Text("内容区") }
            }
        }
    }

    private fun navItemCount(): Int =
        compose.onAllNodesWithTag(TAG_NAV_ITEM).fetchSemanticsNodes().size

    @Test
    fun `宽屏渲染四个常驻导航项`() {
        shell(TianXuanWidthClass.Expanded)
        assertEquals(4, navItemCount())
    }

    @Test
    fun `中等宽度同样渲染四个常驻导航项`() {
        // 11 寸平板横屏落在中等区间，也必须用侧栏而非底栏
        shell(TianXuanWidthClass.Medium)
        assertEquals(4, navItemCount())
    }

    @Test
    fun `紧凑形态不渲染侧栏`() {
        shell(TianXuanWidthClass.Compact)
        assertEquals(0, navItemCount())
    }

    @Test
    fun `内容区在三种形态下都渲染`() {
        // 三种形态各写一条测试：同一个 ComposeTestRule 实例只能 setContent 一次，
        // 而循环里另建 rule 会缺 ActivityScenarioRule 支撑而报
        // 「getScenario 返回 null」。写成三条独立用例最直白，也避免时序陷阱。
        assertContentRendered(TianXuanWidthClass.Compact)
    }

    @Test
    fun `内容区在中等宽度下渲染`() {
        assertContentRendered(TianXuanWidthClass.Medium)
    }

    @Test
    fun `内容区在展开宽度下渲染`() {
        assertContentRendered(TianXuanWidthClass.Expanded)
    }

    /** 每个用例各自 setContent 一次，故可安全复用类级 rule */
    private fun assertContentRendered(widthClass: TianXuanWidthClass) {
        compose.setContent {
            AdaptiveAppShell(
                selected = MainDestination.Home,
                onNavigate = {},
                widthClass = widthClass,
            ) { paneModifier ->
                Box(paneModifier.testTag(TAG_CONTENT)) { Text("内容区") }
            }
        }
        compose.onNodeWithTag(TAG_CONTENT).assertIsDisplayed()
    }

    private val tab = SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab)
    private val labels = mutableMapOf<MainDestination, String>()
    private var width by mutableIntStateOf(360)
    private var visible by mutableStateOf(true)
    private var selected by mutableStateOf(MainDestination.Home)
    private val events = mutableListOf<MainDestination>()
    private var contentTaps = 0

    // 实际页面也会在 Material 下自行调用 RuntimeBottomBar；只测空壳会漏掉双导航。
    private fun renderNavigation(glass: Boolean = false, height: Int = 440, fontScale: Float = 1f) {
        val navigate: (MainDestination) -> Unit = { selected = it; events.add(it) }
        compose.setContent {
            val config = Configuration(LocalConfiguration.current).apply { screenWidthDp = width }
            CompositionLocalProvider(
                LocalConfiguration provides config,
                LocalDensity provides Density(LocalDensity.current.density, fontScale),
                LocalLiquidGlassBackdrop provides if (glass) rememberLayerBackdrop() else null,
            ) {
                MainDestination.entries.forEach {
                    labels[it] = it.navigationTitle(compact = width < 600) + " · " + stringResource(it.labelRes)
                }
                AdaptiveNavigationScaffold(
                    selected = selected,
                    onNavigate = navigate,
                    modifier = Modifier.height(height.dp),
                    hasLiquidBackdrop = glass,
                    bottomBarVisible = visible,
                ) { pane ->
                    Box(pane.testTag(TAG_CONTENT).clickable { contentTaps++ }) {
                        if (!glass) RuntimeBottomBar(selected, navigate)
                    }
                }
            }
        }
    }

    @Test
    @Config(qualifiers = "zh-rCN-w360dp-h640dp")
    fun compactActionsAndWideRailLeadWithTheirFunctionAndRetainStars() {
        renderNavigation()
        val stars = listOf("星图", "天枢", "天璇", "摇光")
        val tasks = listOf("首页", "对话", "项目", "设置")
        val full = listOf("系统概览", "AI 对话", "项目工坊", "应用设置")
        for (i in tasks.indices) {
            compose.onNodeWithContentDescription("${tasks[i]} · ${stars[i]}")
                .assertTextEquals(tasks[i]).assertHasClickAction()
        }
        compose.runOnIdle { width = 840 }
        for (i in full.indices) {
            compose.onNodeWithContentDescription("${full[i]} · ${stars[i]}")
                .assertTextEquals(full[i], stars[i]).assertHasClickAction()
        }
    }

    @Test
    @Config(qualifiers = "en-rUS-w320dp-h640dp")
    fun compactEnglishShowsProjectAndSettingsRatherThanStarNames() {
        width = 320
        renderNavigation()
        compose.onNodeWithContentDescription("Home · Star Chart").assertTextEquals("Home")
        compose.onNodeWithContentDescription("Chat · Tiānshū").assertTextEquals("Chat")
        compose.onNodeWithContentDescription("Projects · Tiānxuán").assertTextEquals("Projects")
        compose.onNodeWithContentDescription("Settings · Yáoguāng").assertTextEquals("Settings")
    }

    @Test
    @Config(qualifiers = "en-rUS-w320dp-h640dp")
    fun narrowGlassTabsKeepVisibleActionsAndLabelsInSyncAtDoubleFontScale() {
        width = 320
        renderNavigation(glass = true, fontScale = 2f)
        compose.onAllNodes(tab).assertCountEquals(4)
        compose.onNodeWithContentDescription("Work · Tiānxuán")
            .assertTextEquals("Work").assertHeightIsAtLeast(48.dp).performClick().assertIsSelected()
        compose.onNodeWithContentDescription("Setup · Yáoguāng")
            .assertTextEquals("Setup").assertWidthIsAtLeast(48.dp).performClick().assertIsSelected()
        assertEquals(listOf(MainDestination.Workspace, MainDestination.Settings), events)
    }

    @Test
    fun materialSwitchesBetweenOneBottomBarAndOneRailAtTheBreakpoints() {
        renderNavigation()
        listOf(599, 600, 839, 840, 360).forEach { dp ->
            compose.runOnIdle { width = dp }
            compose.onAllNodes(tab).assertCountEquals(4)
            assertEquals(if (dp < 600) 0 else 4, navItemCount())
            compose.onNodeWithContentDescription(labels.getValue(selected)).assertIsSelected()
        }
        compose.onNodeWithContentDescription(labels.getValue(MainDestination.Workspace)).performClick()
        compose.onNodeWithContentDescription(labels.getValue(MainDestination.Workspace)).assertIsSelected()
        assertEquals(listOf(MainDestination.Workspace), events)
    }

    @Test
    fun expandedRowCanBeTappedBeyondTheIconAndHasAFullAccessibleLabel() {
        width = 840
        renderNavigation()
        val target = compose.onNodeWithContentDescription(labels.getValue(MainDestination.Agent))
        target.assertHasClickAction().assertHeightIsAtLeast(48.dp).assertWidthIsAtLeast(160.dp)
        target.performTouchInput { click(Offset(width * 0.85f, center.y)) }
        target.assertIsSelected()
        assertEquals(listOf(MainDestination.Agent), events)
    }

    @Test
    fun shortRailCanReachSettingsAtDoubleFontScaleInBothLayouts() {
        width = 600
        renderNavigation(height = 180, fontScale = 2f)
        listOf(600, 840).forEach { dp ->
            compose.runOnIdle { width = dp }
            val target = compose.onNodeWithContentDescription(labels.getValue(MainDestination.Settings))
            target.performScrollTo().assertIsDisplayed().assertHasClickAction()
                .assertHeightIsAtLeast(48.dp).assertWidthIsAtLeast(48.dp).performClick()
            target.assertIsSelected()
        }
        assertEquals(listOf(MainDestination.Settings, MainDestination.Settings), events)
    }

    @Test
    fun hiddenGlassBarDoesNotNavigateStealFocusOrCoverTheBottomOfContent() {
        renderNavigation(glass = true)
        compose.onAllNodes(tab).assertCountEquals(4)
        val agent = compose.onNodeWithContentDescription(labels.getValue(MainDestination.Agent))
        agent.performClick().assertIsSelected()
        val lateClick = compose.onNodeWithContentDescription(labels.getValue(MainDestination.Workspace))
            .fetchSemanticsNode().config[SemanticsActions.OnClick].action!!
        val content = compose.onNodeWithTag(TAG_CONTENT)
        content.performSemanticsAction(SemanticsActions.RequestFocus)
        compose.runOnIdle { visible = false }
        compose.onAllNodes(tab).assertCountEquals(0)
        content.assertIsFocused()
        compose.runOnIdle { lateClick() }
        content.performTouchInput { click(Offset(center.x, height - 32.dp.toPx())) }
        compose.runOnIdle {
            assertEquals(1, contentTaps)
            assertEquals(listOf(MainDestination.Agent), events)
            visible = true
        }
        agent.assertIsDisplayed().assertIsSelected()
        compose.onAllNodes(tab).assertCountEquals(4)
    }

    private companion object {
        const val TAG_CONTENT = "adaptive-content"
        const val TAG_NAV_ITEM = NAV_ITEM_TEST_TAG
    }
}
