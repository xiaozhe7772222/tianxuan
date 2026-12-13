package top.wkbin.tianxuan.ui.git

import org.eclipse.jgit.api.Git
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ExactGitWorktreeTest {
    @get:Rule val temporary = TemporaryFolder()

    @Test fun projectMustOwnTheWorktreeRatherThanFindingAParent() {
        val root = temporary.newFolder("actual-repository")
        Git.init().setDirectory(root).call().close()
        openExactGitWorktree(root.path).use { git -> assertEquals(root.canonicalFile, git.repository.workTree.canonicalFile) }
        val child = root.resolve("only-a-subdirectory").apply { mkdir() }
        assertThrows(GitNotARepoException::class.java) { openExactGitWorktree(child.path) }
    }
}
