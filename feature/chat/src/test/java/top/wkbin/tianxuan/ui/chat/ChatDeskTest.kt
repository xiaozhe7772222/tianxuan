package top.wkbin.tianxuan.ui.chat

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import top.wkbin.tianxuan.core.database.AiModelEntity
import top.wkbin.tianxuan.core.database.RoomQuickPhraseRepository
import top.wkbin.tianxuan.core.model.AgentSkill
import top.wkbin.tianxuan.core.model.ApprovalMode
import top.wkbin.tianxuan.core.model.McpConnectionState
import top.wkbin.tianxuan.core.model.McpServerConfig
import top.wkbin.tianxuan.core.model.McpTransportType
import top.wkbin.tianxuan.core.model.RunMode
import top.wkbin.tianxuan.runtime.ProjectType
import top.wkbin.tianxuan.runtime.WorkspaceProject
import top.wkbin.tianxuan.ui.theme.ThemeStyle
import top.wkbin.tianxuan.ui.theme.TianXuanTheme

/** Actual chat chrome, empty timeline, draft field and tool sheet. No provider, shell or network. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "en-rUS-w412dp-h840dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ChatDeskTest {
    @get:Rule val compose = createComposeRule()
    private val profile = AiModelEntity("id", "Local", "local", "Lyra", createdAt = 1L)
    private var active by mutableStateOf<AiModelEntity?>(profile)
    private var draft by mutableStateOf("")
    private var tools by mutableStateOf(false)
    private var workspace by mutableStateOf("/workspace/Lyra")
    private var sessions = 0
    private var approvals = 0
    private var pick = 0
    private var send = 0
    private var settings = 0
    private var pinned = ""
    private var effort: Pair<String?, String?>? = null
    private lateinit var view: View

    private fun render(dark: Boolean = false, scale: Float = 1f, style: ThemeStyle = ThemeStyle.MATERIAL_YOU) {
        compose.setContent {
            val root = LocalView.current
            SideEffect { view = root }
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, scale)) {
                TianXuanTheme(style = style, darkTheme = dark, dynamicColor = false) {
                    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                        Column(Modifier.fillMaxSize()) {
                            ChatTopBar(
                                workspace, "Debian", active, ApprovalMode.REQUEST, RunMode.BUILD,
                                currentBranch = null, runtimeEvents = emptyList(), running = false,
                                onShowFloatingPermissionDialog = {}, onOpenSessions = { sessions++ }, onOpenModels = { pick++ },
                                onOpenApprovalModes = { approvals++ }, onOpenRunModes = {}, onOpenBranches = {}, onOpenRuntime = {},
                                onOpenBrowser = {}, onOpenRepository = {},
                            )
                            ChatPaneContent(
                                modifier = Modifier.weight(1f).padding(horizontal = 12.dp),
                                sessionId = "chat", messages = emptyList(),
                                chatScroll = rememberChatScrollState("chat"), running = false, status = null,
                                thinkingExpanded = false, thinkingLive = false, liveThinkingMessageId = null,
                                toolResults = emptyMap(), workspace = "/workspace/Lyra",
                                workspaceProject = WorkspaceProject("Lyra", "", "/workspace/Lyra", 0L, projectType = ProjectType.ANDROID),
                                onboardingPrivilege = OnboardingPrivilege.SANDBOX, activeModel = active,
                                onOpenFile = null, onEditMessage = {}, onDeleteMessage = {},
                                error = null, onClearError = {}, matchingCommands = emptyList(),
                                queuedPrompts = emptyList(), onEditQueuedPrompt = {}, onRemoveQueuedPrompt = {},
                                sendMode = ComposerSendMode.NEXT_RUN, input = draft,
                                onInputChanged = { draft = it }, onApplyCommand = { error("No automatic actions") },
                                onSend = { send++ }, onStop = {}, lastAssistantMessageId = null,
                                onRegenerate = {}, onCreateBranch = {}, onRetryTool = {},
                                quickPhrases = RoomQuickPhraseRepository.defaultQuickPhrases,
                                onAddStarter = { draft += it }, onChooseModel = { pick++ },
                                onOpenSkillsMcp = { tools = true },
                                onUpdateReasoning = { mode, value -> effort = mode to value },
                            )
                        }
                    }
                    if (tools) {
                        SkillsAndMcpSheet(
                            protocol = active.chatToolProtocol(),
                            allSkills = listOf(AgentSkill("immutable", "Core skill", "Always on", "", isImmutable = true)),
                            mcpServers = listOf(
                                McpServerConfig("enabled", "Docs", command = "TEST_PRIVATE_COMMAND"),
                                McpServerConfig("disabled", "Old", transportType = McpTransportType.SSE,
                                    serverUrl = "https://example.test/?token=TEST_PRIVATE_URL", isEnabled = false),
                            ),
                            mcpConnectionStates = mapOf(
                                "enabled" to McpConnectionState.ONLINE, "disabled" to McpConnectionState.ONLINE,
                            ),
                            pinnedMentionIds = emptySet(), onDismiss = { tools = false },
                            onToggleSkill = { _, _ -> error("Immutable skill") }, onToggleMcpServer = { _, _ -> },
                            onTogglePin = { pinned = it },
                            onNavigateToSettings = { settings++ },
                        )
                    }
                }
            }
        }
    }

    private fun assertSingleLine(label: String) {
        val node = compose.onNodeWithText(label, useUnmergedTree = true).assertIsDisplayed()
        val layouts = mutableListOf<TextLayoutResult>()
        node.performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
        val layout = layouts.single()
        assertEquals(label, 1, layout.lineCount)
        assertEquals(label, label.length, layout.getLineEnd(0))
        assertTrue(label, !layout.didOverflowHeight && !layout.isLineEllipsized(0))
        val visibleWidth = node.fetchSemanticsNode().boundsInRoot.width
        assertTrue("$label clipped at $visibleWidth", layout.getLineRight(0) - layout.getLineLeft(0) <= visibleWidth + 1f)
    }

    private fun touchHeading(label: String) {
        assertSingleLine(label)
        val header = compose.onNodeWithText(label).assertHasClickAction()
            .assertWidthIsAtLeast(48.dp).assertHeightIsAtLeast(48.dp)
        assertTrue(header.fetchSemanticsNode().config.contains(SemanticsProperties.Heading))
        header.performTouchInput { click() }
        compose.runOnIdle { assertEquals(1, sessions) }
    }

    /** Opt in only; all fixture values above are synthetic, never device or account data. */
    private fun snapshot(name: String) {
        val path = System.getenv("TX_CHAT_SCREENSHOTS")?.takeIf { it.isNotBlank() } ?: return
        compose.runOnIdle {
            val bitmap = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            view.draw(Canvas(bitmap))
            val out = File(path).also { it.mkdirs() }
            File(out, "$name.png").outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
            bitmap.recycle()
        }
    }

    @Test @Config(qualifiers = "zh-rCN-w412dp-h840dp-xhdpi")
    fun darkPhoneOneTapAddsDraftOnly() {
        render(dark = true)
        compose.onNodeWithText("先做哪件事？").assertIsDisplayed()
        compose.onNodeWithContentDescription("技能与 MCP").assertHasClickAction().assertIsDisplayed()
        compose.onNodeWithContentDescription("确认发送").assertIsNotEnabled()
        snapshot("chat-zh-dark")
        touchHeading("天枢 · 对话")
        compose.onNodeWithText("构建 Android 安装包").performScrollTo().performClick()
        compose.onNodeWithContentDescription("确认发送").assertIsEnabled()
        compose.runOnIdle { assertTrue(draft.isNotBlank()); assertEquals(0, send) }
    }

    @Test @Config(qualifiers = "en-rUS-w960dp-h700dp-land-xhdpi")
    fun wideChatPanePlacesExamplesNextToHeadingAndModelSetupRemainsExplicit() {
        active = null
        render()
        val title = compose.onNodeWithText("Where to start?").assertIsDisplayed()
        val starter = compose.onNodeWithText("Check and fix Android project").assertIsDisplayed()
        assertTrue(title.fetchSemanticsNode().boundsInRoot.right < starter.fetchSemanticsNode().boundsInRoot.left)
        snapshot("chat-en-wide")
        touchHeading("Tiānshū · Agent")
        compose.onNodeWithText("Choose or add a model").performClick()
        compose.runOnIdle { assertEquals(1, pick); assertEquals(0, send) }
    }

    @Test @Config(qualifiers = "en-rUS-w320dp-h620dp-xhdpi")
    fun largeTextKeepsAllActionsDistinctAndDraftEditableWhenToolsAreOff() {
        active = profile.copy(toolCallMode = "DISABLED")
        render(scale = 2f)
        snapshot("chat-en-large-type")
        touchHeading("Tiānshū")
        assertSingleLine("/workspace/Lyra · Debian")
        compose.onNodeWithContentDescription("Session list").assertWidthIsAtLeast(48.dp)
            .assertHeightIsAtLeast(48.dp).performTouchInput { click() }
        val request = compose.onNodeWithText("Ask first").assertIsDisplayed()
            .assertWidthIsAtLeast(48.dp).assertHeightIsAtLeast(48.dp)
        assertSingleLine("Ask first")
        request.performTouchInput { click() }
        compose.runOnIdle { assertEquals(2, sessions); assertEquals(1, approvals) }
        val names = listOf("Add attachment", "Skills & MCP", "Reasoning effort", "Context usage", "Send")
        val targets = names.map { name ->
            compose.onNodeWithContentDescription(name).assertIsDisplayed()
                .assertWidthIsAtLeast(48.dp).assertHeightIsAtLeast(48.dp).fetchSemanticsNode().boundsInRoot
        }
        assertTrue(targets.zipWithNext().all { (a, b) -> a.right <= b.left })
        compose.onNodeWithText("Write a message…").assertIsDisplayed()
        compose.onNode(hasSetTextAction()).performTextInput("hello")
        compose.onNodeWithContentDescription("Send").assertIsEnabled().performClick()
        compose.runOnIdle { assertEquals(1, send); assertEquals("hello", draft) }
    }

    @Test @Config(qualifiers = "en-rUS-w320dp-h620dp-xhdpi")
    fun narrowGlassLetsYouInspectLongPathsAndResetsOnWorkspaceChange() {
        workspace = "/workspace/planets/constellations/Andromeda"
        render(dark = true, scale = 2f, style = ThemeStyle.LIQUID_GLASS)
        touchHeading("Tiānshū")
        fun path() = compose.onNodeWithText("$workspace · Debian")
        fun offset() = path().fetchSemanticsNode().config[SemanticsProperties.HorizontalScrollAxisRange].value()
        path().performTouchInput { swipeLeft() }
        compose.waitForIdle()
        assertTrue(offset() > 0f)
        compose.runOnIdle { workspace = "/workspace/planets/constellations/Cassiopeia" }
        assertEquals(0f, offset(), 0.1f)
        compose.onNodeWithText("Build").performScrollTo().assertIsDisplayed()
        assertSingleLine("Build")
        compose.runOnIdle { assertEquals(1, sessions); assertEquals(0, approvals); assertEquals(0, send) }
    }

    @Test fun openingToolsKeepsDraftAndSeparatesProtocolConnectionAndActualAccess() {
        active = profile.copy(toolCallMode = "JSON")
        render()
        compose.onNode(hasSetTextAction()).performTextInput("keep")
        val toolsButton = compose.onNodeWithContentDescription("Skills & MCP")
        assertEquals("Tool protocol · JSON text", toolsButton.fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        toolsButton.performClick()
        compose.onNodeWithText("Tool protocol · JSON text").assertIsDisplayed()
        compose.onNodeWithText("MCP connections: 1 online at last check, 1 enabled").assertIsDisplayed()
        compose.onNodeWithContentDescription("Core skill").assertIsNotEnabled()
        compose.onNodeWithText("MCP 1/2").performClick().assertIsSelected()
        compose.onNodeWithText("STDIO  ·  MCP online").assertExists()
        compose.onNodeWithText("HTTP  ·  MCP disabled").assertExists()
        compose.onNodeWithText("TEST_PRIVATE_", substring = true).assertDoesNotExist()
        compose.onNodeWithText("Pin to this chat").performClick()
        compose.onNodeWithContentDescription("Manage skills and MCP in Settings").performClick()
        compose.runOnIdle {
            assertEquals("enabled", pinned)
            assertEquals(1, settings)
            assertEquals("keep", draft)
            assertEquals(0, send)
        }
    }

    @Test fun reasoningIsAnExplicitProfileChoiceAndReturnsToTheSameDraft() {
        render()
        val control = compose.onNodeWithContentDescription("Reasoning effort").assertIsDisplayed()
        assertEquals("Auto", control.fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        control.performClick()
        compose.onNodeWithText("Deep").performClick()
        compose.runOnIdle { assertEquals("enabled" to "high", effort); assertEquals(0, send) }
    }

    @Test @Config(qualifiers = "zh-rCN-w360dp-h740dp-xhdpi")
    fun glassThemeMaintainsProfileAndToolAccess() {
        render(style = ThemeStyle.LIQUID_GLASS)
        touchHeading("天枢 · 对话")
        compose.onNodeWithText("当前项目：Lyra").assertIsDisplayed()
        compose.onNodeWithContentDescription("技能与 MCP").assertIsDisplayed()
        // Software Bitmap canvases cannot draw the hardware RuntimeShader used by glass.
        compose.onNodeWithContentDescription("技能与 MCP").performClick()
        compose.onNodeWithText("工具协议 · 原生调用").assertIsDisplayed()
    }
}
