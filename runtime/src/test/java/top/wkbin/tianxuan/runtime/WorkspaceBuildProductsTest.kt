package top.wkbin.tianxuan.runtime

import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import top.wkbin.tianxuan.runtime.build.WorkspaceBuildProducts

class WorkspaceBuildProductsTest {
    @get:Rule val tmp = TemporaryFolder()
    private val root by lazy { tmp.newFolder() }
    private val android by lazy { WorkspaceBuildProducts(root, flutter = false, release = false) }
    private val apkDir = "app/build/outputs/apk/debug"
    private val flutterDir = "build/app/outputs/flutter-apk"

    private fun put(path: String, value: String = "new"): File = root.resolve(path).apply {
        parentFile!!.mkdirs()
        writeText(value)
    }

    private fun meta(name: String, variant: String = "debug", filters: String = "[]") = """
        {"artifactType":{"type":"APK"},"variantName":"$variant",
        "elements":[{"type":"SINGLE","filters":$filters,"outputFile":"$name"}]}
    """.trimIndent()

    @Test fun futureMtimeAssetsAndOtherVariantsCannotWin() {
        val stale = put("$apkDir/app-old-debug.apk").apply { setLastModified(System.currentTimeMillis() + 99_999L) }
        val before = android.snapshot()
        put("app/src/main/assets/training.apk")
        put("app/build/outputs/apk/release/app-release.apk")
        put("$apkDir/app-unaligned-debug.apk")
        put("$apkDir/app-unsigned-debug.apk")
        put("app/build/outputs/apk/androidTest/debug/app-androidTest-debug.apk")
        assertNull(android.select(before))
        val expected = put("$apkDir/app-debug.apk")
        assertTrue(stale.lastModified() > expected.lastModified())
        assertEquals(expected, android.select(before)?.file)
    }

    @Test fun changedBytesWithSameSizeAndTimestampAreNotStale() {
        val apk = put("$apkDir/app-debug.apk", "old")
        val previousTime = apk.lastModified()
        val before = android.snapshot()
        apk.writeText("new")
        apk.setLastModified(previousTime)
        assertEquals(apk, android.select(before)?.file)
        val retry = android.snapshot()
        apk.setLastModified(previousTime + 12_000)
        assertNull(android.select(retry))
    }

    @Test fun flutterReleaseCannotBecomeDebugOrAsset() {
        val build = WorkspaceBuildProducts(root, flutter = true, release = true)
        val before = build.snapshot()
        put("$flutterDir/app-debug.apk")
        put("$flutterDir/app-profile.apk")
        put("$flutterDir/other-release.apk")
        put("android/app/build/outputs/apk/release/app-release.apk")
        assertNull(build.select(before))
        val release = put("$flutterDir/app-release.apk")
        assertEquals(release, build.select(before)?.file)
        put("$flutterDir/app-arm64-v8a-release.apk")
        assertNull(build.select(before))
    }

    @Test fun noAutomaticSelectionAcrossChangedModulesOrFlavors() {
        val before = android.snapshot()
        put("other/build.gradle.kts")
        val other = put("other/build/outputs/apk/debug/other-debug.apk")
        assertEquals(other, android.select(before)?.file)
        put("app/build/outputs/apk/free/debug/app-free-debug.apk")
        assertNull(android.select(before))
    }

    @Test fun metadataAllowsCustomNameOnlyInExpectedVariantAndDirectory() {
        val before = android.snapshot()
        val custom = put("$apkDir/out.apk")
        val meta = put("$apkDir/output-metadata.json", meta("out.apk"))
        assertEquals(custom, android.select(before)?.file)
        meta.writeText(meta("out.apk", variant = "release"))
        assertNull(android.select(before))
        meta.writeText(meta("../out.apk"))
        assertNull(android.select(before))
        val wrong = put("$apkDir/app-release.apk")
        meta.writeText(meta(wrong.name))
        assertNull(android.select(before))
    }

    @Test fun metadataAloneCannotTurnAnExistingBinaryIntoAFreshOne() {
        put("$apkDir/out.apk")
        val before = android.snapshot()
        put("$apkDir/output-metadata.json", meta("out.apk"))
        assertNull(android.select(before))
    }

    @Test fun rejectsMalformedMetadataAndFiltersOtherAbis() {
        val before = android.snapshot()
        val dir = "app/build/outputs/apk/free/debug"
        val candidate = put("$dir/app-free-debug.apk")
        val descriptor = put("$dir/output-metadata.json", "{")
        assertNull(android.select(before))
        descriptor.writeText("[]")
        assertNull(android.select(before))
        descriptor.writeText(meta(candidate.name, "freeDebug", """[{"filterType":"ABI","value":"x86_64"}]"""))
        assertNull(android.select(before))
        descriptor.writeText(meta(candidate.name, "freeDebug", """[{"filterType":"ABI","value":"arm64-v8a"}]"""))
        assertEquals(candidate, android.select(before)?.file)
    }

    @Test fun skipsLinkedModuleBuildDirectoryAndIndividualApk() {
        val outside = tmp.newFolder()
        outside.resolve("outputs/apk/debug").mkdirs()
        outside.resolve("outputs/apk/debug/external-debug.apk").writeText("outside")
        val app = root.resolve("app").apply { mkdir() }
        Files.createSymbolicLink(app.resolve("build").toPath(), outside.toPath())
        val dir = root.resolve("build/outputs/apk/debug").apply { mkdirs() }
        Files.createSymbolicLink(dir.resolve("external-debug.apk").toPath(), tmp.newFile().toPath())
        assertTrue(android.snapshot().isEmpty())
        assertNull(android.select(emptyMap()))
    }

    @Test fun privateBytesRemainStableWhenWorkspaceAndDownloadChange() = runBlocking {
        val cache = tmp.newFolder()
        val downloads = tmp.newFolder()
        val source = put("$apkDir/app-debug.apk")
        val product = checkNotNull(android.select(emptyMap()))
        var bytes = 0L
        product.withPrivateCopy(cache, {}) { staged ->
            source.writeText("bad")
            val exported = staged.publish(downloads, "今天", {}) { n, _ -> bytes = n }
            assertEquals("今天.apk", exported.name)
            assertEquals("new", exported.readText())
            exported.writeText("not the file to install")
            assertEquals("new", staged.file.readText())
        }
        assertEquals(3L, bytes)
        assertTrue(cache.list()!!.isEmpty())
    }

    @Test fun refusesModifiedSourceBeforeStagingAndCleansUp() {
        val cache = tmp.newFolder()
        val source = put("$apkDir/app-debug.apk")
        val product = checkNotNull(android.select(emptyMap()))
        source.writeText("bad")
        assertThrows(IllegalStateException::class.java) {
            runBlocking { product.withPrivateCopy(cache, {}) { throw AssertionError("must not install") } }
        }
        assertTrue(cache.list()!!.isEmpty())
    }

    @Test fun cancellationLeavesExistingDownloadIntactAndRemovesTemporaryFiles() {
        val downloads = tmp.newFolder()
        val old = downloads.resolve("demo.apk").apply { writeText("old") }
        put("$apkDir/app-debug.apk", "a".repeat(100_000))
        val product = checkNotNull(android.select(emptyMap()))
        assertThrows(CancellationException::class.java) {
            product.publish(downloads, "demo", {}) { _, _ -> throw CancellationException() }
        }
        assertEquals("old", old.readText())
        assertEquals(listOf("demo.apk"), downloads.list()!!.toList())
    }

    @Test fun publishingRejectsEscapingNameOrLinkedDestination() {
        val downloads = tmp.newFolder()
        val outside = tmp.newFile().apply { writeText("keep") }
        put("$apkDir/app-debug.apk")
        val product = checkNotNull(android.select(emptyMap()))
        assertThrows(IllegalArgumentException::class.java) {
            product.publish(downloads, "../outside", {}) { _, _ -> }
        }
        Files.createSymbolicLink(downloads.resolve("demo.apk").toPath(), outside.toPath())
        assertThrows(IllegalStateException::class.java) {
            product.publish(downloads, "demo", {}) { _, _ -> }
        }
        assertEquals("keep", outside.readText())
        assertFalse(downloads.list()!!.any { it.endsWith(".part") })
    }
}
