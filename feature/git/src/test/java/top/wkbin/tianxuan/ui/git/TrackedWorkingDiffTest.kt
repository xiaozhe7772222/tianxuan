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

    @Test
    fun rendersUnstoredUnicodeBlobAgainstTheIndex() = withRepo { git, root ->
        val path = root.resolve("测试 🌏.txt")
        path.writeText("index\n")
        git.add().addFilepattern(".").call()
        path.writeText("新内容 🌟\n")
        val diff = formatTrackedWorkingDiff(git.repository, 8000)
        assertTrue(diff, diff.contains("-index\n+新内容 🌟"))
    }

    @Test
    fun previewsDeletionWithoutReadingIgnoredOrUntrackedContent() = withRepo { git, root ->
        val path = root.resolve("tracked.txt")
        path.writeText("removed\n")
        root.resolve(".gitignore").writeText("ignored.txt\n")
        git.add().addFilepattern(".").call()
        check(path.delete())
        root.resolve("ignored.txt").writeText("ignored-content\n")
        root.resolve("private.txt").writeText("untracked-content\n")
        val diff = formatTrackedWorkingDiff(git.repository, 8000)
        assertTrue(diff, diff.contains("-removed"))
        assertFalse(diff, diff.contains("ignored-content"))
        assertFalse(diff, diff.contains("untracked-content"))
    }

    @Test
    fun symlinkReplacementDoesNotIncludeExternalContents() = withRepo { git, root ->
        val path = root.resolve("tracked.txt")
        path.writeText("ordinary\n")
        git.add().addFilepattern(".").call()
        val external = temporary.newFile().apply { writeText("outside\n") }
        check(path.delete())
        try {
            Files.createSymbolicLink(path.toPath(), external.toPath())
        } catch (unsupported: UnsupportedOperationException) {
            assumeNoException(unsupported)
        } catch (denied: java.nio.file.FileSystemException) {
            assumeNoException(denied) // Windows without permission to create symlinks
        }
        assertFalse(formatTrackedWorkingDiff(git.repository, 8000).contains("outside"))
    }

    @Test
    fun boundsEachFileAndTheWholePreviewOnUnicodeBoundaries() = withRepo { git, root ->
        val large = root.resolve("a.txt")
        val next = root.resolve("b.txt")
        large.writeText("start\n")
        next.writeText("before\n")
        git.add().addFilepattern(".").call()
        large.writeText("🌟".repeat(5000) + "\n")
        next.writeText("after\n")
        val diff = formatTrackedWorkingDiff(git.repository, 8000)
        assertTrue(diff, diff.contains("已截断"))
        assertTrue(diff, diff.contains("+after"))
        assertTrue(diff.length < 2000)
        val bound = diff.indexOf("🌟") + 1
        assertTrue(bound > 0)
        val short = formatTrackedWorkingDiff(git.repository, bound)
        assertTrue(short.length <= bound)
        assertFalse(short.last().isHighSurrogate())
        assertEquals("", formatTrackedWorkingDiff(git.repository, 0))
    }
}
