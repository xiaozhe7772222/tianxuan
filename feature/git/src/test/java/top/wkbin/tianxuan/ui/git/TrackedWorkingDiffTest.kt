package top.wkbin.tianxuan.ui.git

import java.io.File
import java.nio.file.Files
import org.eclipse.jgit.api.Git
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNoException
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class TrackedWorkingDiffTest {
    @get:Rule val temporary = TemporaryFolder()

    private fun withRepo(test: (Git, File) -> Unit) {
        val root = temporary.newFolder()
        Git.init().setDirectory(root).call().use { git -> test(git, root) }
    }

    private fun commitAll(git: Git) {
        git.add().addFilepattern(".").call()
        git.commit().setAuthor("Test", "test@example.invalid").setCommitter("Test", "test@example.invalid")
            .setMessage("initial").call()
    }

    @Test
    fun previewsOnlyStagedPathsOnFirstCommit() = withRepo { git, root ->
        root.resolve("new.txt").writeText("selected\n")
        git.add().addFilepattern("new.txt").call()
        root.resolve("other.txt").writeText("other-content\n")
        val diff = formatCommitPreview(git.repository, 8000)
        assertTrue(diff, diff.contains("+selected"))
        assertFalse(diff, diff.contains("other.txt"))
        assertFalse(diff, diff.contains("other-content"))
    }

    @Test
    fun partiallyStagedFileUsesOnlyItsSelectedVersion() = withRepo { git, root ->
        val selected = root.resolve("selected.txt")
        val unrelated = root.resolve("other.txt")
        selected.writeText("before\n")
        unrelated.writeText("original\n")
        commitAll(git)
        selected.writeText("in-index\n")
        git.add().addFilepattern("selected.txt").call()
        selected.writeText("unstaged edit\n")
        unrelated.writeText("not selected\n")
        val diff = formatCommitPreview(git.repository, 8000)
        assertTrue(diff, diff.contains("-before\n+in-index"))
        assertFalse(diff, diff.contains("unstaged edit"))
        assertFalse(diff, diff.contains("other.txt"))
        assertFalse(diff, diff.contains("not selected"))
        for (limit in listOf(0, 1, 7, 32, 128)) {
            assertTrue(formatCommitPreview(git.repository, limit).length <= limit)
        }
    }

    @Test
    fun aiPreviewNeverReturnsUnstagedContents() = withRepo { git, root ->
        val f = root.resolve("tracked.txt")
        f.writeText("committed")
        commitAll(git)
        f.writeText("private unsent change")
        assertEquals("", formatCommitPreview(git.repository, 8000))
    }

    @Test
    fun rendersUnstoredUnicodeBlobAgainstTheIndex() = withRepo { git, root ->
        val path = root.resolve("测试 🌏.txt")
        path.writeText("index\n")
        commitAll(git)
        path.writeText("新内容 🌟\n")
        val diff = formatCommitPreview(git.repository, 8000, stagedOnly = false)
        assertTrue(diff, diff.contains("-index\n+新内容 🌟"))
    }

    @Test
    fun previewsDeletionWithoutReadingIgnoredOrUntrackedContent() = withRepo { git, root ->
        val path = root.resolve("tracked.txt")
        path.writeText("removed\n")
        root.resolve(".gitignore").writeText("ignored.txt\n")
        commitAll(git)
        check(path.delete())
        root.resolve("ignored.txt").writeText("ignored-content\n")
        root.resolve("private.txt").writeText("untracked-content\n")
        val diff = formatCommitPreview(git.repository, 8000, stagedOnly = false)
        assertTrue(diff, diff.contains("-removed"))
        assertFalse(diff, diff.contains("ignored-content"))
        assertFalse(diff, diff.contains("untracked-content"))
    }

    @Test
    fun symlinkReplacementDoesNotIncludeExternalContents() = withRepo { git, root ->
        val path = root.resolve("tracked.txt")
        path.writeText("ordinary\n")
        commitAll(git)
        val external = temporary.newFile().apply { writeText("outside\n") }
        check(path.delete())
        try {
            Files.createSymbolicLink(path.toPath(), external.toPath())
        } catch (unsupported: UnsupportedOperationException) {
            assumeNoException(unsupported)
        } catch (denied: java.nio.file.FileSystemException) {
            assumeNoException(denied) // Windows without permission to create symlinks
        }
        assertFalse(formatCommitPreview(git.repository, 8000, stagedOnly = false).contains("outside"))
    }

    @Test
    fun boundsEachFileAndTheWholePreviewOnUnicodeBoundaries() = withRepo { git, root ->
        val large = root.resolve("a.txt")
        val next = root.resolve("b.txt")
        large.writeText("start\n")
        next.writeText("before\n")
        commitAll(git)
        large.writeText("🌟".repeat(5000) + "\n")
        next.writeText("after\n")
        val diff = formatCommitPreview(git.repository, 8000, stagedOnly = false)
        assertTrue(diff, diff.contains("已截断"))
        assertTrue(diff, diff.contains("+after"))
        assertTrue(diff.length < 2000)
        val bound = diff.indexOf("🌟") + 1
        assertTrue(bound > 0)
        val short = formatCommitPreview(git.repository, bound, stagedOnly = false)
        assertTrue(short.length <= bound)
        assertFalse(short.last().isHighSurrogate())
        assertEquals("", formatCommitPreview(git.repository, 0, stagedOnly = false))
    }
}
