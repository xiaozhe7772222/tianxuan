package top.wkbin.tianxuan.runtime

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.OutputStream
import java.nio.file.Files
import java.util.concurrent.CancellationException
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class WorkspaceArchiveTest {
    @get:Rule val tmp = TemporaryFolder()

    private fun zip(vararg paths: Pair<String, String>): ByteArray =
        ByteArrayOutputStream().apply {
            ZipOutputStream(this).use { stream ->
                for ((path, data) in paths) {
                    stream.putNextEntry(ZipEntry(path))
                    stream.write(data.toByteArray())
                    stream.closeEntry()
                }
            }
        }.toByteArray()

    private fun importBytes(bytes: ByteArray, dir: File = tmp.newFolder()): File = dir.apply {
        WorkspaceArchive.extract(bytes.inputStream(), "input.ZIP", dir)
    }

    private fun roundTrip(prepare: File.() -> Unit): File {
        val source = tmp.newFolder().apply(prepare)
        val archive = WorkspaceArchive.stageExport(source, "工程1", tmp.newFolder())
        val published = ByteArrayOutputStream()
        WorkspaceArchive.publish(archive, published)
        assertArrayEquals(archive.readBytes(), published.toByteArray())
        return importBytes(published.toByteArray())
    }

    private fun rejected(bytes: ByteArray, limits: WorkspaceArchive.Limits = WorkspaceArchive.Limits()) {
        val target = tmp.newFolder()
        assertThrows(Exception::class.java) {
            WorkspaceArchive.extract(bytes.inputStream(), "bad.zip", target, limits)
        }
        assertEquals(emptyList<String>(), target.list()!!.toList())
    }

    @Test fun preservesSingleSourceTreeAndUnicode() {
        val result = roundTrip {
            resolve("src/代码").mkdirs()
            resolve("src/代码/主.kt").writeText("天玄")
        }
        assertEquals("天玄", result.resolve("src/代码/主.kt").readText())
        assertFalse(result.resolve("代码").exists())
    }

    @Test fun preservesEmptyProject() {
        assertTrue(roundTrip {}.list()!!.isEmpty())
    }

    @Test fun preservesOneEmptyDirectory() {
        val result = roundTrip { resolve("src").mkdir() }
        assertTrue(result.resolve("src").isDirectory)
    }

    @Test fun preservesNestedEmptiesAndOrdinaryDotFiles() {
        val result = roundTrip {
            resolve("a/b/c").mkdirs()
            resolve(".env.example").writeText("EXAMPLE")
            resolve("__MACOSX").mkdir()
        }
        assertTrue(result.resolve("a/b/c").isDirectory)
        assertTrue(result.resolve("__MACOSX").isDirectory)
        assertEquals("EXAMPLE", result.resolve(".env.example").readText())
    }

    @Test fun ignoresUnlinkMarkerAndSymlinks() {
        val target = tmp.newFile().apply { writeText("private") }
        val result = roundTrip {
            resolve(WorkspaceArchive.UNLINKED).writeText("removed")
            Files.createSymbolicLink(resolve("link").toPath(), target.toPath())
            Files.createSymbolicLink(resolve("loop").toPath(), toPath())
            resolve("visible").writeText("ok")
        }
        assertEquals(listOf("visible"), result.list()!!.toList())
        assertEquals("private", target.readText())
    }

    @Test fun refusesPartialExportsWithoutRemovingOldOrNestedStaging() {
        listOf(".tianxuan-import-staging", "nested/.tianxuan-import-staging-42").forEach { name ->
            val dir = tmp.newFolder()
            val cache = tmp.newFolder()
            val draft = dir.resolve(name).apply { mkdirs() }.resolve("draft").apply { writeText("partial") }
            assertThrows(IllegalArgumentException::class.java) { WorkspaceArchive.stageExport(dir, "project", cache) }
            assertTrue(cache.list()!!.isEmpty())
            assertEquals("partial", draft.readText())
        }
    }

    @Test fun preservesExternalRepositoryConvention() {
        val result = importBytes(zip(
            "./" to "", "./repo-main/" to "", "repo-main/settings.gradle.kts" to "gradle",
            "repo-main/app/build.gradle" to "android", "__MACOSX/._ignored" to "resource",
        ))
        assertEquals("gradle", result.resolve("settings.gradle.kts").readText())
        assertEquals("android", result.resolve("app/build.gradle").readText())
        assertFalse(result.resolve("repo-main").exists())
        assertFalse(result.resolve("__MACOSX").exists())
    }

    @Test fun importsLegacyFlatZip() {
        val result = importBytes(zip("README.md" to "flat", "src/main.kt" to "source"))
        assertEquals("flat", result.resolve("README.md").readText())
        assertEquals("source", result.resolve("src/main.kt").readText())
    }

    @Test fun supportsOrdinaryWindowsSeparators() {
        assertEquals("k", importBytes(zip("repo\\src\\main" to "k")).resolve("src/main").readText())
    }

    @Test fun reportsCompressedThenUncompressedBytesIncludingFinalCount() {
        val events = mutableListOf<Pair<Int, Long>>()
        WorkspaceArchive.extract(
            zip("repo/a" to "abc", "repo/b" to "🎨").inputStream(), "demo.zip", tmp.newFolder(),
            onProgress = { entries, bytes -> events += entries to bytes },
        )
        assertEquals(0, events.first().first)
        assertTrue(events.first().second > 0)
        assertEquals(2 to 7L, events.last())
    }

    @Test fun providerCloseFailureDoesNotPublishFiles() {
        val dir = tmp.newFolder()
        val stream = object : java.io.ByteArrayInputStream(zip("a" to "data")) {
            override fun close() { throw IOException("SAF close failed") }
        }
        assertThrows(IOException::class.java) { WorkspaceArchive.extract(stream, "demo.zip", dir) }
        assertTrue(dir.list()!!.isEmpty())
    }

    @Test fun cancellationBeforeExtractionCleansStaging() {
        val dir = tmp.newFolder()
        assertThrows(CancellationException::class.java) {
            WorkspaceArchive.extract(zip("a" to "abc").inputStream(), "demo.zip", dir,
                checkActive = { throw CancellationException() })
        }
        assertTrue(dir.list()!!.isEmpty())
    }

    @Test fun cancellationDuringPromotionRollsBackOnlyPromotedChildren() {
        val dir = tmp.newFolder()
        assertThrows(CancellationException::class.java) {
            WorkspaceArchive.extract(zip("a" to "a", "b" to "b").inputStream(), "demo.zip", dir,
                checkActive = {
                    if (dir.resolve("a").exists() || dir.resolve("b").exists()) {
                        dir.resolve("external").writeText("keep")
                        throw CancellationException()
                    }
                })
        }
        assertEquals(listOf("external"), dir.list()!!.toList())
    }

    @Test fun refusesNonEmptyDestinationWithoutDeletingItsOldStaging() {
        val dir = tmp.newFolder()
        dir.resolve(".tianxuan-import-staging").mkdir()
        dir.resolve(".tianxuan-import-staging/keep").writeText("keep")
        assertThrows(IllegalArgumentException::class.java) { importBytes(zip("a" to "bad"), dir) }
        assertEquals("keep", dir.resolve(".tianxuan-import-staging/keep").readText())
    }

    @Test fun rejectsSymlinkDestination() {
        val real = tmp.newFolder()
        val alias = tmp.newFolder().resolve("alias")
        Files.createSymbolicLink(alias.toPath(), real.toPath())
        assertThrows(IllegalArgumentException::class.java) { importBytes(zip("a" to "data"), alias) }
        assertTrue(real.list()!!.isEmpty())
    }

    @Test fun rejectsAbsoluteAndEscapingPaths() {
        listOf("/abs", "../escape", "repo/../../escape", "\\server\\share", "C:\\src", "./C:drive",
            "a/..\\b", "a\u0000b", "dir/".repeat(130) + "deep").forEach { path ->
            rejected(zip("README" to "ok", path to "bad"))
        }
    }

    @Test fun rejectsDuplicateAndAliasedFiles() {
        rejected(zip("src/main" to "a", "./src/main" to "b"))
        rejected(zip("src/main" to "a", "src\\main" to "b"))
        rejected(zip("a" to "a", "a/b" to "b"))
        rejected(zip("a/b" to "b", "a" to "a"))
    }

    @Test fun rejectsReservedMarkersAndDirectoryPayload() {
        rejected(zip("repo/.tianxuan-unlinked-project" to "bad"))
        rejected(zip("repo/.tianxuan-import-staging/item" to "bad"))
        rejected(zip("repo/nested/.tianxuan-import-staging-42/item" to "partial"))
        rejected(zip("repo/dir/" to "data", "repo/readme" to "ok"))
    }

    @Test fun rejectsMalformedAndTruncatedZip() {
        rejected("not zip".toByteArray())
        rejected(zip())
        val valid = zip("a" to "data")
        rejected(valid.copyOf(valid.size - 22))
    }

    @Test fun rejectsWrongCrc() {
        val bytes = zip("a" to "payload")
        val start = bytes.indices.first { i ->
            i + 4 <= bytes.size && bytes.copyOfRange(i, i + 4).contentEquals(byteArrayOf(80, 75, 1, 2))
        }
        bytes[start + 16] = (bytes[start + 16].toInt() xor 1).toByte()
        rejected(bytes)
    }

    @Test fun enforcesEveryBudgetAndAcceptsExactBoundary() {
        val data = zip("a" to "aaaa", "b" to "bb")
        val limits = WorkspaceArchive.Limits(entries = 2, perFile = 4, total = 6, compressed = data.size.toLong())
        rejected(data, limits.copy(entries = 1))
        rejected(data, limits.copy(perFile = 3))
        rejected(data, limits.copy(total = 5))
        rejected(data, limits.copy(compressed = data.size - 1L))
        val target = tmp.newFolder()
        WorkspaceArchive.extract(data.inputStream(), "demo.zip", target, limits)
        assertEquals("aaaa", target.resolve("a").readText())
        assertEquals("bb", target.resolve("b").readText())
    }

    @Test fun failedStageDoesNotLeavePartialArchive() {
        val cache = tmp.newFolder()
        val project = tmp.newFolder().apply { resolve("a").writeText("abc") }
        assertThrows(IllegalArgumentException::class.java) {
            WorkspaceArchive.stageExport(project, "demo", cache, WorkspaceArchive.Limits(perFile = 2))
        }
        assertTrue(cache.list()!!.isEmpty())
    }

    @Test fun stagedZipIsCompleteBeforePublication() {
        val project = tmp.newFolder().apply { resolve("readme").writeText("hello") }
        val archive = WorkspaceArchive.stageExport(project, "demo", tmp.newFolder())
        ZipFile(archive).use { zipped ->
            assertEquals(2, zipped.size())
            assertEquals("hello", zipped.getInputStream(zipped.getEntry("demo/readme")).reader().readText())
        }
        var closed = false
        val output = object : OutputStream() {
            override fun write(b: Int) { throw IOException("provider failed") }
            override fun close() { closed = true }
        }
        assertThrows(IOException::class.java) { WorkspaceArchive.publish(archive, output) }
        assertTrue(closed)
    }

    @Test fun refusesExportIntoSourceTree() {
        val project = tmp.newFolder()
        assertThrows(IllegalArgumentException::class.java) { WorkspaceArchive.stageExport(project, "demo", project) }
        assertTrue(project.list()!!.isEmpty())
    }
}
