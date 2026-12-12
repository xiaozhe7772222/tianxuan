package top.wkbin.tianxuan.runtime

import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import top.wkbin.tianxuan.runtime.build.ApkArtifactVerifier

class ApkArtifactVerifierTest {
    @get:Rule val temp = TemporaryFolder()
    private val manifest = "AndroidManifest.xml" to "<manifest/>"

    // 只构造结构测试 ZIP，不冒充已由 Android 包管理器验证的签名 APK。
    private fun archive(vararg entries: Pair<String, String>): File = temp.newFile().apply {
        ZipOutputStream(outputStream()).use { zip ->
            for ((name, text) in entries) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(text.toByteArray())
                zip.closeEntry()
            }
        }
    }

    @Test fun missingEmptyAndNonZipFilesFail() {
        assertFalse(ApkArtifactVerifier.verify(File(temp.root, "missing.apk")).isValid)
        assertFalse(ApkArtifactVerifier.verify(temp.newFile()).isValid)
        assertFalse(ApkArtifactVerifier.verify(temp.newFile().apply { writeText("not a zip") }).isValid)
    }

    @Test fun zipMustContainANonemptyRegularManifestAtTheRoot() {
        for (file in listOf(
            archive(),
            archive("classes.dex" to "dex"),
            archive("folder/AndroidManifest.xml" to "<manifest/>"),
            archive("AndroidManifest.xml/" to ""),
            archive("AndroidManifest.xml" to ""),
        )) {
            val result = ApkArtifactVerifier.verify(file)
            assertFalse(result.isValid)
            assertTrue(result.message.contains("AndroidManifest.xml"))
        }
    }

    @Test fun resourceOnlyApkDoesNotRequireDexOrNativeCode() {
        val result = ApkArtifactVerifier.verify(archive(manifest, "resources.arsc" to "resources"))
        assertTrue(result.isValid)
        assertTrue(result.nativeAbis.isEmpty())
    }

    @Test fun multidexAndArm64LibrariesPass() {
        val result = ApkArtifactVerifier.verify(archive(
            manifest, "classes.dex" to "a", "classes2.dex" to "b", "lib/arm64-v8a/libdemo.so" to "test",
        ))
        assertTrue(result.isValid)
        assertEquals(setOf("arm64-v8a"), result.nativeAbis)
    }

    @Test fun unsupportedLibrariesRemainRejectedAndDiagnosticsAreBounded() {
        val libraries = (1..25).map { "lib/x86/lib$it.so" to "test" }
        val file = archive(manifest, "lib/arm64-v8a/libgood.so" to "test", *libraries.toTypedArray())
        val result = ApkArtifactVerifier.verify(file)
        assertFalse(result.isValid)
        assertEquals(setOf("arm64-v8a", "x86"), result.nativeAbis)
        assertEquals(20, result.rejectedEntries.size)
    }

    @Test fun duplicateCriticalEntriesAreRejected() {
        for (name in listOf("AndroidManifest.xml", "resources.arsc", "classes.dex", "classes2.dex", "lib/arm64-v8a/libdemo.so")) {
            // ZipOutputStream 不允许直接写重名项。生成等长别名，同步替换本地头与中央目录里的 ASCII 名。
            val alias = "~" + name.drop(1)
            val entries = mutableListOf(manifest, alias to "duplicate")
            if (name != manifest.first) entries += name to "original"
            val file = archive(*entries.toTypedArray())
            val bytes = file.readBytes().toString(Charsets.ISO_8859_1).replace(alias, name)
            file.writeBytes(bytes.toByteArray(Charsets.ISO_8859_1))
            val result = ApkArtifactVerifier.verify(file)
            assertFalse(name, result.isValid)
            assertTrue(name, result.message.contains(name))
        }
    }
}
