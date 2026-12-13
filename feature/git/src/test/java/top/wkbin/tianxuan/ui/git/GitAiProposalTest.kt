package top.wkbin.tianxuan.ui.git

import org.junit.Assert.*
import org.junit.Test

class GitAiProposalTest {
    private val pending = GitUiState(projectPath = "a", operation = GitOperation.AI_MESSAGE)
    @Test fun lateResultKeepsTheDraftTheUserTyped() {
        assertEquals("mine", pending.copy(commitMessageDraft = "mine").finishAiProposal("a", "generated").commitMessageDraft)
        assertEquals("generated", pending.finishAiProposal("a", "generated").commitMessageDraft)
    }

    @Test fun lateResultAndErrorNeverLandInANewProjectOrSupersedeOtherOperations() {
        val next = pending.copy(projectPath = "b", commitMessageDraft = "for b")
        assertEquals(next.copy(operation = null), next.finishAiProposal("a", "from a"))
        assertEquals(next.copy(operation = null), next.finishAiProposal("a", null, "old error"))
        val committing = next.copy(operation = GitOperation.COMMIT)
        assertEquals(committing, committing.finishAiProposal("b", "late"))
    }
}
