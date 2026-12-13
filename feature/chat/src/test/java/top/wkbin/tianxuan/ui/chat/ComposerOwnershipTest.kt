package top.wkbin.tianxuan.ui.chat

import android.content.ActivityNotFoundException
import android.net.Uri
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.ActivityResultRegistryOwner
import androidx.activity.result.contract.ActivityResultContract
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTextInput
import androidx.core.app.ActivityOptionsCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.After
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.feature.chat.R

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ComposerOwnershipTest {
    @get:Rule val compose = createComposeRule()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val owners = MutableStateFlow("a")
    private val drafts = SessionComposerDrafts<ChatAttachment>(owners, scope, DraftSnapshot(), {}, {}, {})
    private lateinit var send: String
    private var launch: ((Boolean) -> Unit)? = null
    private var active by mutableStateOf("a")
    private var pickerUnavailable = false
    private val picked = mutableListOf<Triple<List<Uri>, Boolean, String>>()
    private val registry = object : ActivityResultRegistry() {
        var code: Int? = null
        var mime = ""
        override fun <I, O> onLaunch(
            requestCode: Int, contract: ActivityResultContract<I, O>, input: I, options: ActivityOptionsCompat?,
        ) {
            if (pickerUnavailable) throw ActivityNotFoundException()
            code = requestCode
            mime = input.toString()
        }
    }

    @After fun close() = scope.cancel()

    private fun renderPicker() {
        val host = object : ActivityResultRegistryOwner {
            override val activityResultRegistry: ActivityResultRegistry = registry
        }
        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides host) {
                val action = rememberComposerAttachmentPicker(active) { uris, image, owner ->
                    picked += Triple(uris, image, owner)
                }
                SideEffect { launch = action }
            }
        }
    }

    @Test fun latePlatformResultTargetsTheOriginalOwnerAndCancelledRequestUnlocksPicker() {
        renderPicker()
        compose.runOnIdle { launch!!(true); active = "b" }
        val uri = Uri.parse("content://picker/image")
        compose.runOnIdle {
            assertNull(launch)
            assertEquals("image/*", registry.mime)
            assertTrue(registry.dispatchResult(registry.code!!, listOf(uri)))
        }
        compose.runOnIdle {
            assertEquals(listOf(Triple(listOf(uri), true, "a")), picked)
            launch!!(false)
        }
        compose.runOnIdle {
            assertEquals("*/*", registry.mime)
            assertTrue(registry.dispatchResult(registry.code!!, emptyList<Uri>()))
        }
        compose.runOnIdle { assertNotNull(launch); assertEquals(1, picked.size) }
    }

    @Test fun absentDocumentProviderDoesNotCrashOrLockFuturePicks() {
        renderPicker()
        compose.runOnIdle { pickerUnavailable = true; launch!!(false) }
        compose.runOnIdle {
            pickerUnavailable = false
            launch!!(true)
            assertEquals("image/*", registry.mime)
            assertTrue(picked.isEmpty())
        }
    }

    private fun renderComposer() {
        compose.setContent {
            val draft by drafts.state.collectAsState()
            val owner = draft.owner
            val label = stringResource(R.string.chat_send)
            SideEffect { send = label }
            MaterialTheme {
                Column {
                    ChatComposer(
                        sessionId = owner, running = false, initializing = false, status = null,
                        activity = chatToolActivity(emptyList(), emptyMap(), false), workspace = "",
                        input = draft.content.text, onInputChanged = { drafts.input(it, owner) },
                        onSend = {}, onStop = {}, sendMode = ComposerSendMode.NEXT_RUN,
                        matchingCommands = emptyList(), onApplyCommand = {},
                        matchingMentions = emptyList(), onApplyMention = {},
                        attachments = draft.content.attachments, attachmentsProcessing = draft.processing,
                        onAttachmentsPicked = { _, _, _ -> }, onRemoveAttachment = {},
                        queuedPrompts = emptyList(), onEditQueuedPrompt = {}, onRemoveQueuedPrompt = {},
                        onConvertToSteer = {}, knownMentionNames = emptyList(), attachedMentions = emptyList(),
                        onRemoveMention = {}, pinnedCapabilities = emptyList(), onUnpinMention = {},
                        onOpenSkillsMcp = {}, activeModel = null, onUpdateReasoning = { _, _ -> },
                        contextUsage = ContextUsage(),
                    )
                }
            }
        }
    }

    private fun assertInput(expected: String) {
        val editor = compose.onNode(hasSetTextAction()).fetchSemanticsNode()
        assertEquals(expected, editor.config[SemanticsProperties.EditableText].text)
    }

    @Test fun actualComposerKeepsTextAttachmentsAndPendingSendScopedAcrossTabs() {
        renderComposer()
        compose.onNode(hasSetTextAction()).performTextInput("alpha")
        assertInput("alpha")
        compose.onNodeWithContentDescription(send).assertIsEnabled()
        val lease = compose.runOnIdle { drafts.beginImport("a")!! }
        compose.onNodeWithContentDescription(send).assertIsNotEnabled()
        compose.runOnIdle { owners.value = "b" }
        assertInput("")
        compose.onNode(hasSetTextAction()).performTextInput("beta")
        compose.onNodeWithContentDescription(send).assertIsEnabled()
        val file = ChatAttachment(name = "owned-a.txt", isImage = false, sizeBytes = 1, uri = Uri.parse("content://a/1"))
        compose.runOnIdle { drafts.finish(lease, listOf(file)) }
        compose.onNodeWithText("owned-a.txt").assertDoesNotExist()
        assertInput("beta")
        compose.runOnIdle { owners.value = "a" }
        compose.onNodeWithText("owned-a.txt").assertExists()
        compose.onNodeWithContentDescription(send).assertIsEnabled()
        assertInput("alpha")
    }
}
