package top.wkbin.tianxuan.ui.settings

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import top.wkbin.tianxuan.ui.theme.ThemeStyle
import top.wkbin.tianxuan.ui.theme.TianXuanTheme

/** Real About controls and themes; no updater, system browser or network is started. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "en-rUS-w412dp-h840dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TianXuanBrandTest {
    @get:Rule val compose = createComposeRule()
    private val events = mutableListOf<String>()
    private var about by mutableStateOf(false)
    private lateinit var view: View

    private fun render(preview: Boolean = true, dark: Boolean = false, scale: Float = 1f, glass: Boolean = false) {
        compose.setContent {
            val root = LocalView.current
            SideEffect { view = root }
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, scale)) {
                TianXuanTheme(
                    style = if (glass) ThemeStyle.LIQUID_GLASS else ThemeStyle.MATERIAL_YOU,
                    darkTheme = dark, dynamicColor = false,
                ) {
                    AboutCommunityContent(
                        version = if (preview) "0.41.0-workbench" else "0.41.0",
                        workbenchPreview = preview, checking = false, autoCheckUpdates = true,
                        onBack = { events += "back" }, onOpenAbout = { about = true },
                        onOpenSponsor = { events += "sponsor" }, onOpenNotes = { events += "notes" },
                        onOpenReleases = { events += "releases" }, onCheckUpdates = { events += "check" },
                        onAutoCheckChange = { events += "auto" }, onReplayGuides = { events += "guides" },
                    )
                    if (about) {
                        AboutAppDialog(
                            buildLabel = aboutBuildLabel("0.41.0-workbench", preview),
                            onDismiss = { about = false },
                            onOpenReleaseNotes = { events += "notes" },
                        )
                    }
                }
            }
        }
    }

    private fun snapshot(name: String) {
        val dir = System.getenv("TX_BRAND_SCREENSHOTS")?.takeIf { it.isNotBlank() } ?: return
        compose.runOnIdle {
            val image = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            view.draw(Canvas(image))
            File(File(dir).also { it.mkdirs() }, "$name.png").outputStream().use {
                assertTrue(image.compress(Bitmap.CompressFormat.PNG, 100, it))
            }
            image.recycle()
        }
    }

    private fun assertLabelFits(label: String) {
        val layouts = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText(label, useUnmergedTree = true).assertIsDisplayed()
            .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
        val layout = layouts.single()
        assertFalse(label, layout.didOverflowHeight)
        repeat(layout.lineCount) { line ->
            assertFalse(label, layout.isLineEllipsized(line))
            assertTrue(label, layout.getLineRight(line) - layout.getLineLeft(line) <= layout.size.width + 1f)
        }
    }

    @Test @Config(qualifiers = "zh-rCN-w412dp-h840dp-xhdpi")
    fun workbenchInNightModeOpensRealAboutDialogWithoutStartingAnUpdate() {
        render(dark = true)
        val heading = compose.onNodeWithText("关于与社区").assertIsDisplayed()
        assertTrue(heading.fetchSemanticsNode().config.contains(SemanticsProperties.Heading))
        compose.onNodeWithContentDescription("天玄 Logo").assertDoesNotExist()
        compose.onNodeWithText("v0.41.0 · 工作台预览").assertIsDisplayed()
        compose.onNodeWithText("检查新版本").assertDoesNotExist()
        compose.onNodeWithText("启动时自动检查更新").assertDoesNotExist()
        snapshot("about-zh-night")
        compose.onNodeWithText("关于天玄 · TianXuan").assertHeightIsAtLeast(48.dp).performClick()
        compose.onNodeWithText("天玄 · TianXuan").assertIsDisplayed()
        compose.onNodeWithText("确定").performClick()
        compose.onNodeWithText("查看发布页").performClick()
        compose.onNodeWithText("本版更新日志").performClick()
        compose.runOnIdle { assertEquals(listOf("releases", "notes"), events) }
    }

    @Test @Config(qualifiers = "en-rUS-w320dp-h640dp-xhdpi")
    fun twoHundredPercentTypeLeavesRoomForThePreviewAndReleaseAction() {
        render(scale = 2f)
        snapshot("about-en-large-type")
        assertLabelFits("About")
        assertLabelFits("About TianXuan")
        assertLabelFits("v0.41.0 · Workbench preview")
        assertLabelFits("View releases")
        assertLabelFits("This side-by-side preview does not use the stable update channel.")
        compose.onNodeWithText("Release notes").performScrollTo().assertIsDisplayed().performClick()
        compose.runOnIdle { assertEquals(listOf("notes"), events) }
    }

    @Test @Config(qualifiers = "en-rUS-w960dp-h700dp-land-xhdpi")
    fun nonWorkbenchBuildKeepsTheNormalUpdateAction() {
        render(preview = false)
        assertLabelFits("About & community")
        val header = compose.onNodeWithText("v0.41.0").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val width = view.width.toFloat()
        assertTrue("Tablet card must be centered", kotlin.math.abs(header.center.x - width / 2f) <= 1f)
        assertTrue("Tablet card should not stretch edge to edge", header.width <= width * 0.75f)
        compose.onNodeWithText("View releases").assertDoesNotExist()
        compose.onNodeWithText("Check for updates at startup").assertIsDisplayed()
        snapshot("about-en-tablet")
        compose.onNodeWithText("Check for updates").assertHasClickAction().performClick()
        compose.runOnIdle { assertEquals(listOf("check"), events) }
    }

    @Test fun glassKeepsBackNavigationAndAnAccessiblePreviewAction() {
        render(glass = true)
        compose.onNodeWithContentDescription("TianXuan logo").assertDoesNotExist()
        compose.onNodeWithText("About TianXuan").assertHasClickAction().assertIsDisplayed()
        compose.onNodeWithText("View releases").assertHasClickAction().performClick()
        compose.onNodeWithContentDescription("Back").assertIsDisplayed().performClick()
        compose.runOnIdle { assertEquals(listOf("releases", "back"), events) }
    }
}
