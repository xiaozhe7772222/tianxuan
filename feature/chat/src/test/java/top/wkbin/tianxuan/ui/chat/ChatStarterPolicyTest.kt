package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.core.model.ExecutionMode
import top.wkbin.tianxuan.core.model.QuickPhrase
import top.wkbin.tianxuan.runtime.ProjectType
import top.wkbin.tianxuan.runtime.privilege.PrivilegeAvailability
import top.wkbin.tianxuan.runtime.privilege.PrivilegeState

class ChatStarterPolicyTest {
    @Test fun neverSuggestDisabledOrUnrelatedTasksEvenWhenNothingMatches() {
        val android = QuickPhrase("android", "Android", "Check", targetProjectType = "ANDROID", isBuiltin = true)
        val general = QuickPhrase("general", "Run", "/run ", isBuiltin = true)
        val custom = QuickPhrase("mine", "Mine", "my own prompt")
        val excluded = listOf(general.copy(isEnabled = false), android, custom.copy(content = " "))
        assertTrue(matchingStarters(excluded, ProjectType.FLUTTER).isEmpty())
        assertTrue(matchingStarters(excluded, null).isEmpty())
        assertEquals(
            listOf(custom, android, general),
            matchingStarters(listOf(general, android, custom), ProjectType.ANDROID),
        )
    }

    @Test fun staleTapAndEmptyOwnerCannotWriteAnyDraftOrDropAnAttachment() {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
        try {
            val owner = MutableStateFlow("a")
            val drafts = SessionComposerDrafts<String>(owner, scope, DraftSnapshot(), {}, {}, {})
            drafts.input("existing")
            drafts.updatePins("a") { setOf("keep") }
            val pickup = drafts.beginImport("a")!!
            drafts.appendStarter("a", "/clear")
            drafts.appendStarter("", "incorrect")
            drafts.appendStarter("a", " ")
            owner.value = "b"
            drafts.appendStarter("a", "stale")
            assertEquals("", drafts.current().content.text)
            owner.value = "a"
            assertTrue(drafts.current().processing)
            assertTrue(drafts.finish(pickup, listOf("kept.txt")))
            assertEquals(
                DraftContent("existing\n\n/clear", listOf("kept.txt"), setOf("keep")),
                drafts.current().content,
            )
            drafts.discard("a")
            drafts.appendStarter("a", "deleted")
            assertTrue(drafts.current().content.text.isEmpty())
        } finally {
            scope.cancel()
        }
    }

    @Test fun aPreferredOrCheckingRootModeIsNotAnActiveGrant() {
        val root = PrivilegeState(
            preferredMode = ExecutionMode.ROOT,
            effectiveMode = ExecutionMode.ROOT,
            availability = PrivilegeAvailability.ACTIVE,
        )
        assertEquals(OnboardingPrivilege.ROOT_READY, root.onboardingPrivilege())
        assertNull(root.copy(availability = PrivilegeAvailability.CHECKING).onboardingPrivilege())
        assertEquals(OnboardingPrivilege.SANDBOX_FALLBACK, root.copy(availability = PrivilegeAvailability.DEGRADED).onboardingPrivilege())
        assertEquals(OnboardingPrivilege.SANDBOX, root.copy(effectiveMode = ExecutionMode.PROOT).onboardingPrivilege())
        assertEquals(OnboardingPrivilege.SHIZUKU_READY, root.copy(effectiveMode = ExecutionMode.SHIZUKU).onboardingPrivilege())
    }
}
