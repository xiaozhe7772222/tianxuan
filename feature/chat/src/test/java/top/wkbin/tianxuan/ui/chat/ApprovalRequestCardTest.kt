package top.wkbin.tianxuan.ui.chat

import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AgentApprovalRequestEntity
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.harness.ApprovalPolicyEngine

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ApprovalRequestCardTest {
    @get:Rule val compose = createComposeRule()
    private val args = """{"path":"report.txt","content":"draft"}"""
    private val original = AgentApprovalRequestEntity(
        id = "first", sessionId = "session", toolCallId = "call", toolName = "write",
        argumentsJson = args, workspace = "/workspace/notes", riskLevel = "normal",
        reason = "fixture", summary = "Write report.txt", createdAt = 1L,
        argsHash = ApprovalPolicyEngine.argsHash(args),
    )
    private var request by mutableStateOf(original)
    private val answers = mutableListOf<Boolean>()
    private lateinit var remember: String
    private lateinit var approve: String
    private lateinit var once: String
    private lateinit var expired: String

    private fun render() {
        compose.setContent {
            val toggle = stringResource(R.string.chat_approval_remember_session)
            val confirm = stringResource(R.string.chat_approve_continue)
            val oneTime = stringResource(R.string.chat_approval_once)
            val timeout = stringResource(R.string.chat_approval_expired)
            SideEffect {
                remember = toggle
                approve = confirm
                once = oneTime
                expired = timeout
            }
            ApprovalRequestCard(request, onApprove = { answers.add(it) }, onReject = { error("not expected") })
        }
        compose.waitForIdle()
    }

    @Test fun newCardCannotInheritCheckmarkOrPendingSubmission() {
        render()
        compose.onNodeWithText(remember).assertIsOff().performClick().assertIsOn()
        compose.onNodeWithText(approve).performClick().assertIsNotEnabled()
        compose.runOnIdle { request = original.copy(id = "second") }
        compose.onNodeWithText(remember).assertIsOff()
        compose.onNodeWithText(approve).assertIsEnabled().performClick()
        compose.runOnIdle { assertEquals(listOf(true, false), answers) }
    }

    @Test fun oneTimeRequestsCannotOfferOrInheritSessionGrants() {
        render()
        compose.onNodeWithText(remember).performClick()
        compose.runOnIdle { request = original.copy(id = "server", toolName = "use_capability") }
        compose.onNodeWithText(remember).assertDoesNotExist()
        compose.onNodeWithText(once).assertIsDisplayed()
        compose.onNodeWithText(approve).performClick()
        compose.runOnIdle { request = original.copy(id = "sensitive", riskLevel = "high") }
        compose.onNodeWithText(remember).assertDoesNotExist()
        compose.onNodeWithText(once).assertIsDisplayed()
        compose.onNodeWithText(approve).performClick()
        compose.runOnIdle { assertEquals(listOf(false, false), answers) }
    }

    @Test fun expiredRequestCannotBeApproved() {
        request = original.copy(expiresAt = 1L)
        render()
        compose.onNodeWithText(remember).assertDoesNotExist()
        compose.onNodeWithText(expired).assertIsDisplayed()
        compose.onNodeWithText(approve).assertIsNotEnabled()
        compose.runOnIdle { assertEquals(0, answers.size) }
    }
}
