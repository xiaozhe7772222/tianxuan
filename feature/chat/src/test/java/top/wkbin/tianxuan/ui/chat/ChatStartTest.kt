package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.Density
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AiModelEntity
import top.wkbin.tianxuan.core.database.RoomQuickPhraseRepository
import top.wkbin.tianxuan.core.model.QuickPhrase
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.harness.HarnessMessage
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.runtime.ProjectType
import top.wkbin.tianxuan.runtime.WorkspaceProject

/** Exercise the actual timeline and composer together, not a separate preview. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "en-rUS-w360dp-h760dp")
class ChatStartTest {
    @get:Rule val compose = createComposeRule()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val owners = MutableStateFlow("a")
    private val drafts = SessionComposerDrafts<ChatAttachment>(owners, scope, DraftSnapshot(), {}, {}, {})
    private val defaults = RoomQuickPhraseRepository.defaultQuickPhrases
    private var messages by mutableStateOf<List<HarnessMessage>>(emptyList())
    private var model by mutableStateOf<AiModelEntity?>(null)
    private var chosen = 0

    @After fun close() = scope.cancel()

    private fun render(phrases: List<QuickPhrase>, fontScale: Float = 1f) {
        compose.setContent {
            val draft by drafts.state.collectAsState()
            val owner = draft.owner
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale)) {
                MaterialTheme {
                    ChatPaneContent(
                        modifier = Modifier.fillMaxSize(), sessionId = owner, messages = messages,
                        chatScroll = rememberChatScrollState(owner), running = false, status = null,
                        thinkingExpanded = false, thinkingLive = false, liveThinkingMessageId = null,
                        toolResults = emptyMap(), workspace = "/workspace/Lyra",
                        workspaceProject = WorkspaceProject("Lyra", "", "/workspace/Lyra", 0L, projectType = ProjectType.ANDROID),
                        onboardingPrivilege = OnboardingPrivilege.ROOT_READY, activeModel = model,
                        onOpenFile = null, onEditMessage = {}, onDeleteMessage = {},
                        error = null, onClearError = {}, matchingCommands = emptyList(),
                        queuedPrompts = emptyList(), onEditQueuedPrompt = {}, onRemoveQueuedPrompt = {},
                        sendMode = ComposerSendMode.NEXT_RUN, input = draft.content.text,
                        onInputChanged = { drafts.input(it, owner) },
                        onApplyCommand = { error("Draft must not run a slash-command action") },
                        onSend = { error("Draft must never be sent automatically") }, onStop = {},
                        lastAssistantMessageId = null, onRegenerate = {}, onCreateBranch = {}, onRetryTool = {},
                        quickPhrases = phrases, onAddStarter = { drafts.appendStarter(owner, it) },
                        onChooseModel = { chosen++ },
                    )
                }
            }
        }
    }

    private fun assertEditor(text: String) {
        val editor = compose.onNode(hasSetTextAction()).fetchSemanticsNode()
        assertEquals(text, editor.config[SemanticsProperties.EditableText].text)
    }

    @Test fun setupOpensOnlyWhenSelectedAndClearIsEditableTextEvenWithAnExistingDraft() {
        drafts.input("keep this")
        render(listOf(QuickPhrase("mine", "My shortcut", "/clear")))
        compose.onNodeWithText("TianXuan · Tiānshū").assertIsDisplayed()
        compose.onNodeWithText("Project: Lyra").assertExists()
        compose.onNodeWithText("Choose or add a model").performScrollTo().performClick()
        compose.runOnIdle {
            assertEquals(1, chosen)
            model = AiModelEntity("m", "model", "local", "offline", createdAt = 1L)
        }
        compose.onNodeWithText("Choose or add a model").assertDoesNotExist()
        val row = compose.onNodeWithText("My shortcut").performScrollTo().assertHasClickAction()
        assertEquals("Add to draft", row.fetchSemanticsNode().config[SemanticsActions.OnClick].label)
        row.performClick()
        assertEditor("keep this\n\n/clear")
        compose.runOnIdle { owners.value = "b" }
        assertEditor("")
        compose.runOnIdle { owners.value = "a" }
        assertEditor("keep this\n\n/clear")
        compose.runOnIdle { messages = listOf(UserMessage("first", 1L, "hello")) }
        compose.onNodeWithText("TianXuan · Tiānshū").assertDoesNotExist()
        compose.onNodeWithText("My shortcut").assertDoesNotExist()
    }

    @Test fun everyPristineFactoryPhraseIsLocalizedAndAnEditedBuiltinRemainsUntouched() {
        val context = RuntimeEnvironment.getApplication()
        for (phrase in defaults) {
            val localized = phrase.localizedStarter(context)
            assertFalse("unexpected fallback for " + phrase.id, (localized.title + localized.description + localized.content).any { it in '一'..'龥' })
            val edited = phrase.copy(content = "定制 / keep exactly")
            assertEquals(edited, edited.localizedStarter(context))
        }
        render(defaults)
        compose.onNodeWithText("Check and fix Android project").performScrollTo().performClick()
        assertEditor(context.getString(R.string.chat_android_check_prompt))
        compose.onNodeWithText("Build Flutter APK").assertDoesNotExist()
    }

    @Test @Config(qualifiers = "zh-rCN-w320dp-h640dp")
    fun largeTextOnNarrowScreenKeepsOverflowPhrasesReachable() {
        render(defaults, fontScale = 1.6f)
        compose.onNodeWithText("北斗指路，落笔有据").assertExists()
        compose.onNodeWithText("运行代码").assertDoesNotExist()
        compose.onNodeWithText("更多短语（6）").performScrollTo().assertIsDisplayed().performClick()
        compose.onNodeWithText("运行代码").performScrollTo().assertIsDisplayed().performClick()
        assertEditor("/run ")
    }
}
