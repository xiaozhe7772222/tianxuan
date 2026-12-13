package top.wkbin.tianxuan.ui.settings

import android.content.Context
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.DeviceConfigurationOverride
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.Locales
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.text.intl.LocaleList
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.harness.prompt.PromptVariableResolver

@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TianXuanPromptExampleTest {
    @get:Rule val compose = createComposeRule()

    private val original = "My {{char}} answers {{user}}."
    private var saved by mutableStateOf("")
    private var language by mutableStateOf("zh-CN")
    private val writes = mutableListOf<String>()

    private fun displayCard() {
        compose.setContent {
            DeviceConfigurationOverride(DeviceConfigurationOverride.Locales(LocaleList(language))) {
                MaterialTheme {
                    Column(Modifier.verticalScroll(rememberScrollState())) {
                        SystemPromptCustomCard(
                            enabled = true,
                            onEnabledChange = {},
                            prompt = saved,
                            onPromptChange = { writes += it; saved = it },
                            charName = "问舟",
                            onCharNameChange = {},
                            userName = "小余",
                            onUserNameChange = {},
                        )
                    }
                }
            }
        }
    }

    @Test
    fun latePreferencesPreviewDismissalAndLocaleSwitchLeaveTheSavedPromptUntouched() {
        displayCard()
        // DataStore first emits an empty value; the persisted text arrives after composition.
        compose.runOnIdle { saved = original }
        compose.onNodeWithText(original).assertExists()
        compose.onNodeWithText("预览天玄示例").performScrollTo().assertIsDisplayed().performClick()
        compose.onNodeWithText("天玄提示词示例").assertIsDisplayed()
        compose.onNodeWithText("取消").performClick()
        compose.runOnIdle { language = "en-US" }
        compose.onNodeWithText("Preview example").performScrollTo().assertIsDisplayed().performClick()
        compose.onNodeWithText("Cancel").performClick()
        compose.mainClock.advanceTimeBy(600)
        compose.onNodeWithText(original).assertExists()
        compose.runOnIdle {
            assertTrue(writes.isEmpty())
            assertEquals(original, saved)
        }
    }

    @Test
    fun onlyConfirmationReplacesTheTemplateAndBothTranslationsResolveTheChosenNames() {
        saved = original
        displayCard()
        compose.onNodeWithText("预览天玄示例").performScrollTo().assertIsDisplayed().performClick()
        compose.runOnIdle { assertTrue(writes.isEmpty()) }
        compose.onNodeWithText("使用示例").performClick()
        compose.mainClock.advanceTimeBy(600)
        compose.runOnIdle {
            assertEquals(1, writes.size)
            assertTrue(saved.contains("北斗指路，落笔有据"))
            language = "en-US"
        }
        compose.onNodeWithText("Preview example").performScrollTo().assertIsDisplayed().performClick()
        compose.runOnIdle { assertEquals(1, writes.size) }
        compose.onNodeWithText("Use example").performClick()
        compose.mainClock.advanceTimeBy(600)
        compose.runOnIdle {
            assertEquals(2, writes.size)
            assertTrue(saved.contains("TianXuan"))
            val context = ApplicationProvider.getApplicationContext<Context>()
            for (template in writes) {
                val resolved = PromptVariableResolver.resolve(
                    template, context, modelName = "Demo", charName = "问舟", userName = "小余",
                )
                assertFalse(resolved.contains("{{"))
                assertTrue(resolved.contains("问舟"))
                assertTrue(resolved.contains("小余"))
                assertTrue(resolved.contains("Demo"))
            }
        }
    }

    @Test
    fun editingPersistsOnlyTheLatestDraftAfterTheDebounce() {
        saved = original
        displayCard()
        compose.onNodeWithText(original).performScrollTo().performTextReplacement("first")
        compose.onNodeWithText("first").performTextReplacement("second {{char}}")
        compose.mainClock.advanceTimeBy(600)
        compose.runOnIdle {
            assertEquals(listOf("second {{char}}"), writes)
            assertEquals(saved, writes.single())
        }
    }
}
