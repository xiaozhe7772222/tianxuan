package top.wkbin.tianxuan.core.network

import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.asResponseBody
import okio.Buffer
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import top.wkbin.tianxuan.core.model.AppUpdateInfo

/** 所有响应均由应用拦截器在内存中生成，不访问更新服务，不启动真正的安装器。 */
class UpdateTransferTest {
    @get:Rule val temporary = TemporaryFolder()
    private val app = UpdateApkIdentity("top.wkbin.tianxuan", 52, "0.36.4", setOf("production"))
    private val candidate = app.copy(versionCode = 53, versionName = "0.37.0")
    private val url = "https://updates.example.invalid/app.apk"
    private val digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" // abc
    private val info = AppUpdateInfo(
        currentVersion = "0.36.4", latestVersion = "0.37.0", hasUpdate = true,
        releaseTitle = "", releaseNotes = "", releaseUrl = "https://example.invalid/releases",
        apkDownloadUrl = url, apkSizeBytes = 3L, apkSha256 = digest, apkVersionCode = 53,
    )
    private val requested = AtomicInteger()
    private val opened = AtomicInteger()

    private fun fixture(
        payload: String = "abc",
        size: Long = payload.length.toLong(),
        status: Int = 200,
        finalUrl: String? = null,
    ): UpdateTransfer {
        val client = OkHttpClient.Builder().addInterceptor { chain ->
            requested.incrementAndGet()
            val req = finalUrl?.let { chain.request().newBuilder().url(it).build() } ?: chain.request()
            Response.Builder().request(req).protocol(Protocol.HTTP_1_1).code(status).message("fixture")
                .body(Buffer().writeUtf8(payload).asResponseBody(contentLength = size)).build()
        }.build()
        return UpdateTransfer(client)
    }

    private suspend fun rejected(
        transfer: UpdateTransfer,
        selected: AppUpdateInfo = info,
        inspect: (File) -> Unit = {},
    ) {
        val dir = temporary.newFolder()
        val failure = runCatching {
            transfer.requestInstall(selected, dir, { _, _ -> }, inspect) { opened.incrementAndGet() }
        }.exceptionOrNull()
        assertNotNull(failure)
        assertEquals(0, opened.get())
        assertEquals(emptyList<String>(), dir.list().orEmpty().toList())
    }

    @Test fun validDownloadOpensOnlyTheInspectedCopy() = runBlocking {
        val dir = temporary.newFolder()
        val order = mutableListOf<String>()
        var inspected: File? = null
        fixture(size = -1).requestInstall(info, dir, { n, total -> order += "$n/$total" }, { file ->
            assertEquals("abc", file.readText())
            inspected = file
            order += "verified"
        }) { file ->
            assertEquals(inspected, file)
            order += "requested"
        }
        assertEquals(listOf("3/3", "verified", "requested"), order)
        assertTrue(requireNotNull(inspected).isFile)
    }

    @Test fun rejectsInsecureAddressBeforeAnyRequest() = runBlocking {
        val transfer = fixture()
        listOf("http://example.invalid/app.apk", "file:///local.apk", "https://u:p@example.invalid/a",
            "https://example.invalid/app.apk\n").forEach {
            rejected(transfer, info.copy(apkDownloadUrl = it))
        }
        assertEquals(0, requested.get())
    }

    @Test fun rejectsInvalidMetadataBeforeAnyRequest() = runBlocking {
        val transfer = fixture()
        rejected(transfer, info.copy(apkSha256 = "abc123"))
        rejected(transfer, info.copy(apkSizeBytes = 0))
        rejected(transfer, info.copy(apkSizeBytes = MAX_UPDATE_BYTES + 1))
        rejected(transfer, info.copy(hasUpdate = false))
        assertEquals(0, requested.get())
    }

    @Test fun rejectsRedirectDowngradePartialAndErrors() = runBlocking {
        rejected(fixture(finalUrl = "http://example.invalid/unsafe.apk"))
        rejected(fixture(status = 206))
        rejected(fixture(status = 404))
    }

    @Test fun enforcesBothHeadersAndBytesEvenForChunkedBodies() = runBlocking {
        rejected(fixture(size = MAX_UPDATE_BYTES + 1), info.copy(apkSizeBytes = null))
        rejected(fixture(size = 4))
        rejected(fixture(payload = "ab", size = -1))
        rejected(fixture(payload = "abcd", size = -1))
        rejected(fixture(payload = "", size = -1), info.copy(apkSizeBytes = null, apkSha256 = null))
        rejected(fixture(payload = "ab", size = 3), info.copy(apkSizeBytes = null, apkSha256 = null))
    }

    @Test fun badChecksumIsNotHandedToPackageManager() = runBlocking {
        var inspected = false
        rejected(fixture(payload = "xyz")) { inspected = true }
        assertFalse(inspected)
    }

    @Test fun validChecksumNeverOverridesBadIdentity() = runBlocking {
        val transfer = fixture()
        for (bad in listOf(
            candidate.copy(packageName = "top.wkbin.tianxuan.debug"),
            candidate.copy(signers = emptySet()),
            candidate.copy(signers = setOf("other")),
            candidate.copy(signers = setOf("production", "other")),
            candidate.copy(versionCode = 52),
            candidate.copy(versionCode = 51),
            candidate.copy(versionCode = 54),
            candidate.copy(versionName = "0.38.0"),
        )) {
            rejected(transfer) { bad.verifyUpgradeOf(app, info) }
        }
        candidate.verifyUpgradeOf(app, info)
    }

    @Test fun legacyDigestlessManifestsStillRequireAnUpgradeWithMatchingIdentity() = runBlocking {
        val legacy = info.copy(apkSizeBytes = null, apkSha256 = null, apkVersionCode = null)
        rejected(fixture(), legacy) { app.verifyUpgradeOf(app, legacy) }
        rejected(fixture(), legacy) { candidate.verifyUpgradeOf(app.copy(signers = emptySet()), legacy) }
        fixture(size = -1).requestInstall(legacy, temporary.newFolder(), { _, _ -> },
            { candidate.verifyUpgradeOf(app, legacy) }) { opened.incrementAndGet() }
        assertEquals(1, opened.get())
    }

    @Test fun overlappingTransfersDoNotOverwriteOrDeleteOtherHandoffs() = runBlocking {
        val dir = temporary.newFolder()
        val transfer = fixture()
        val outputs = List(4) {
            async {
                var openedFile: File? = null
                transfer.requestInstall(info, dir, { _, _ -> }, {}) { file -> openedFile = file }
                checkNotNull(openedFile)
            }
        }.awaitAll()
        assertEquals(4, outputs.toSet().size)
        assertTrue(outputs.all { it.readText() == "abc" })
    }

    @Test fun failureToOpenInstallerRemovesTheStagedFile() = runBlocking {
        val dir = temporary.newFolder()
        val result = runCatching {
            fixture().requestInstall(info, dir, { _, _ -> }, {}) { error("installer unavailable") }
        }
        assertTrue(result.isFailure)
        assertEquals(0, dir.listFiles().orEmpty().size)
    }

    @Test fun cancellationWhileInspectingCannotLaunchInstallerOrLeaveAPartial() = runBlocking {
        val dir = temporary.newFolder()
        val inspecting = CountDownLatch(1)
        val resume = CountDownLatch(1)
        val task = launch(start = CoroutineStart.UNDISPATCHED) {
            fixture().requestInstall(info, dir, { _, _ -> }, {
                inspecting.countDown()
                check(resume.await(5, TimeUnit.SECONDS))
            }) { opened.incrementAndGet() }
        }
        try {
            assertTrue(inspecting.await(5, TimeUnit.SECONDS))
            task.cancelAndJoin()
        } finally {
            resume.countDown()
        }
        withTimeout(5_000) { while (dir.listFiles().orEmpty().isNotEmpty()) delay(5) }
        assertEquals(0, opened.get())
    }

    @Test fun refusesUnboundedManifestEvenWithUnknownLength() = runBlocking {
        val transfer = fixture("x".repeat(1024 * 1024 + 1), size = -1)
        assertTrue(runCatching { transfer.manifest(url, "0.36.4") }.isFailure)
        assertEquals("abc", fixture().manifest(url, "0.36.4"))
    }

    @Test fun nativeRuntimeMustHaveANonemptyArm64Library() {
        fun archive(path: String, data: ByteArray): File = temporary.newFile().apply {
            ZipOutputStream(outputStream()).use { zip ->
                zip.putNextEntry(ZipEntry(path))
                zip.write(data)
            }
        }
        val bytes = byteArrayOf(42)
        verifyUpdateNativeLibraries(archive("lib/arm64-v8a/libfoo.so", bytes))
        assertTrue(runCatching { verifyUpdateNativeLibraries(archive("lib/x86/libfoo.so", bytes)) }.isFailure)
        assertTrue(runCatching { verifyUpdateNativeLibraries(archive("lib/arm64-v8a/a/foo.so", bytes)) }.isFailure)
        assertTrue(runCatching { verifyUpdateNativeLibraries(archive("lib/arm64-v8a/libfoo.so", byteArrayOf())) }.isFailure)
    }
}
