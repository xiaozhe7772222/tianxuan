package top.wkbin.tianxuan.ui.settings

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.model.AgentPlugin

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class PluginPreferenceHeaderTest {
    @get:Rule val compose = createComposeRule()

    private fun checkLabels(empty: String, partial: String, none: String, scope: String) {
        val first = AgentPlugin("a", "A", "", isEnabled = true)
        val second = AgentPlugin("b", "B", "", isEnabled = false)
        val plugins = mutableStateOf(emptyList<AgentPlugin>())
        compose.setContent { PluginPreferenceHeader(plugins.value) }
        compose.onNodeWithText(empty).assertIsDisplayed()
        compose.onNodeWithText("0/0", substring = true).assertDoesNotExist()
        compose.runOnIdle { plugins.value = listOf(first, second) }
        compose.onNodeWithText(partial).assertIsDisplayed()
        compose.onNodeWithText(scope).assertIsDisplayed()
        compose.runOnIdle { plugins.value = listOf(first.copy(isEnabled = false), second) }
        compose.onNodeWithText(none).assertIsDisplayed()
        compose.onNodeWithText(partial).assertDoesNotExist()
    }

    @Test @Config(qualifiers = "zh-rCN-w360dp-h720dp-xhdpi")
    fun chinesePreferenceIsNotPresentedAsLiveStatus() = checkLabels(
        "内置插件偏好", "内置插件偏好（已启用 1/2）", "内置插件偏好（已启用 0/2）",
        "开关只保存偏好，不显示实际运行状态，也不会授予权限。",
    )

    @Test @Config(qualifiers = "en-rUS-w360dp-h720dp-xhdpi")
    fun englishPreferenceIsNotPresentedAsLiveStatus() = checkLabels(
        "Built-in plugin preferences", "Built-in plugins (1/2 enabled)", "Built-in plugins (0/2 enabled)",
        "These switches save preferences. They do not show live status or grant permissions.",
    )
}
