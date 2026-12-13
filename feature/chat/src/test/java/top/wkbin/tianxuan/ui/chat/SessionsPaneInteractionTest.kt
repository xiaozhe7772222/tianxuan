package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Exercise persisted pane state and both entry points, not just the presence of the icons. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "en-rUS-w1280dp-h800dp-land-xhdpi")
class SessionsPaneInteractionTest {
    @get:Rule val compose = createComposeRule()

    private fun awaitPane(tag: String) {
        // State is collected from the real preferences DataStore, not a synchronous fake.
        compose.waitUntil(timeoutMillis = 5_000) {
            compose.onAllNodesWithTag(tag).fetchSemanticsNodes().size == 1
        }
        compose.onNodeWithTag(tag).assertIsDisplayed()
    }

    @Test
    fun collapsedSessionsCanBeReopenedFromRailAndToolbarAtLargeFont() {
        var drawerVisible by mutableStateOf(false)
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 2f)) {
                MaterialTheme {
                    ChatSessionsPane(
                        sessions = emptyList(),
                        currentSessionId = "",
                        workspaces = emptyList(),
                        sessionRunStates = emptyMap(),
                        drawerVisible = drawerVisible,
                        onDrawerVisibleChange = { drawerVisible = it },
                        onSwitch = {},
                        onNew = {},
                        onCreateInWorkspace = {},
                        onDelete = {},
                        onRename = { _, _ -> },
                        onOpenSkills = null,
                        onOpenRuntime = null,
                    ) { Box(it) }
                }
            }
        }

        awaitPane(SESSIONS_PANE_TEST_TAG)
        compose.onNodeWithTag(SESSIONS_PANE_COLLAPSE_TEST_TAG)
            .assertContentDescriptionEquals("Collapse sessions")
            .assertWidthIsAtLeast(48.dp)
            .assertHeightIsAtLeast(48.dp)
            .performClick()
        awaitPane(SESSIONS_PANE_RAIL_TEST_TAG)
        compose.onNodeWithTag(SESSIONS_PANE_RAIL_TEST_TAG)
            .assertHasClickAction()
            .assertContentDescriptionEquals("Expand sessions")
            .assertWidthIsAtLeast(48.dp)
            .performTouchInput { click(percentOffset(0.5f, 0.2f)) }

        awaitPane(SESSIONS_PANE_TEST_TAG)
        compose.onNodeWithTag(SESSIONS_PANE_COLLAPSE_TEST_TAG).performClick()
        awaitPane(SESSIONS_PANE_RAIL_TEST_TAG)
        compose.runOnIdle { drawerVisible = true }
        awaitPane(SESSIONS_PANE_TEST_TAG)
        compose.runOnIdle { assertFalse(drawerVisible) }
    }
}
