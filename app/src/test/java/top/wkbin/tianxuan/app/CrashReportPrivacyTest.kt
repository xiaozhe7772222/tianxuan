// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.app

import android.app.Application
import android.content.ContentResolver
import android.content.ContentValues
import android.content.ContextWrapper
import android.net.Uri
import android.provider.MediaStore
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.OutputStream
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowContentResolver
import top.wkbin.tianxuan.core.common.logging.CrashReporter
import top.wkbin.tianxuan.core.common.logging.SensitiveDataRedactor
import top.wkbin.tianxuan.core.security.SecretRedactor

/** No MediaStore device access. Bytes stay in memory even in the failing baseline. */
@Implements(ContentResolver::class)
class CrashDownloadShadow : ShadowContentResolver() {
    val rows = mutableListOf<ByteArrayOutputStream>()
    var publishCount = 0
    var discardCount = 0
    var acceptPublish = true

    @Implementation
    override fun insert(uri: Uri, values: ContentValues?): Uri {
        check(uri == MediaStore.Downloads.EXTERNAL_CONTENT_URI)
        check(values?.getAsInteger(MediaStore.MediaColumns.IS_PENDING) == 1)
        rows += ByteArrayOutputStream()
        return Uri.withAppendedPath(uri, rows.size.toString())
    }

    @Implementation
    override fun openOutputStream(uri: Uri, mode: String): OutputStream {
        check(mode == "w")
        return rows[uri.lastPathSegment!!.toInt() - 1]
    }

    @Implementation
    override fun update(uri: Uri, values: ContentValues?, where: String?, selectionArgs: Array<out String>?): Int {
        check(values?.getAsInteger(MediaStore.MediaColumns.IS_PENDING) == 0)
        if (!acceptPublish) return 0
        publishCount++
        return 1
    }

    @Implementation
    override fun delete(uri: Uri, where: String?, selectionArgs: Array<out String>?): Int {
        discardCount++
        return 1
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, sdk = [29, 35], shadows = [CrashDownloadShadow::class])
class CrashReportPrivacyTest {
    @get:Rule val temp = TemporaryFolder()
    private val sample = "FIXTURE_BODY_NOT_FOR_EXPORT"
    private val masked = "MASKED_FIXTURE"
    private val latest get() = File(temp.root, "logs/crash/latest.txt")
    private val archive get() = File(temp.root, "logs/crash/reports")
    private lateinit var context: ContextWrapper
    private lateinit var downloads: CrashDownloadShadow

    @Before fun setup() {
        val app = RuntimeEnvironment.getApplication()
        context = object : ContextWrapper(app) {
            override fun getFilesDir() = temp.root
        }
        downloads = Shadow.extract(app.contentResolver)
    }

    private fun reporter(mask: (String) -> String = { it.replace(sample, masked) }) =
        CrashReporter(context, SensitiveDataRedactor(mask))

    private fun report(name: String = "01", value: String = sample) =
        File(archive, "tianxuan-crash-$name.txt").apply { parentFile!!.mkdirs(); writeText(value) }

    private fun marked(file: File) = File(archive, file.name + ".exported").exists()

    /** Invoke the installed handler explicitly; never crash or start a thread. */
    private fun record(reporter: CrashReporter) {
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        val synthetic = IllegalStateException(sample).apply { stackTrace = emptyArray() }
        val owner = Thread("fixture-thread")
        var delegated = 0
        try {
            Thread.setDefaultUncaughtExceptionHandler { thread, cause ->
                assertSame(owner, thread)
                assertSame(synthetic, cause)
                delegated++
            }
            reporter.install()
            Thread.getDefaultUncaughtExceptionHandler()!!.uncaughtException(owner, synthetic)
        } finally {
            Thread.setDefaultUncaughtExceptionHandler(previous)
        }
        assertEquals(1, delegated)
    }

    @Test fun failedMaskNeverPersistsTheReportOrTheRedactorException() {
        record(reporter { error("MASKER_FAILURE") })
        assertTrue(latest.isFile)
        val body = latest.readText()
        assertTrue(body.isNotBlank())
        assertFalse(body.contains(sample))
        assertFalse(body.contains("MASKER_FAILURE"))
        assertFalse(body.contains("fixture-thread"))
        assertEquals(body, archive.listFiles()!!.single().readText())
    }

    @Test fun maskedReportStillPersistsAndPublishesOnlyOnce() {
        val reporter = reporter()
        record(reporter)
        val body = latest.readText()
        assertTrue(body.contains(masked))
        assertFalse(body.contains(sample))
        val file = archive.listFiles()!!.single()
        assertEquals(body, file.readText())
        assertEquals(1, reporter.exportPendingReports())
        assertEquals(body, downloads.rows.single().toString("UTF-8"))
        assertTrue(marked(file))
        assertEquals(0, reporter.exportPendingReports())
        assertEquals(1, downloads.publishCount)
    }

    @Test fun existingLatestAndPendingAreMaskedAgainWithoutChangingTheSources() {
        val file = report()
        latest.writeText(sample)
        val reporter = reporter()
        assertEquals(masked, reporter.latestReport())
        assertEquals(1, reporter.exportPendingReports())
        assertEquals(masked, downloads.rows.single().toString("UTF-8"))
        assertEquals(sample, file.readText())
        assertEquals(sample, latest.readText())
    }

    @Test fun redactorFailurePrecedesAnyDownloadAndLeavesTheReportPending() {
        val file = report()
        val failing = reporter { error("synthetic failure") }
        assertEquals(0, failing.exportPendingReports())
        assertTrue(downloads.rows.isEmpty())
        assertFalse(marked(file))
        assertEquals(sample, file.readText())
        assertEquals(1, reporter().exportPendingReports())
        assertEquals(masked, downloads.rows.single().toString("UTF-8"))
    }

    @Test fun blankResultIsNotACopyOrAnExportReceipt() {
        val file = report()
        val blank = reporter { "   " }
        assertEquals(0, blank.exportPendingReports())
        assertTrue(downloads.rows.isEmpty())
        assertFalse(marked(file))
        assertEquals(sample, file.readText())
    }

    @Test fun malformedOversizeReportStaysPrivateAndUnmodified() {
        val body = "x".repeat(3 * 256 * 1024 + 1)
        val file = report(value = body)
        var calls = 0
        assertEquals(0, reporter { calls++; it }.exportPendingReports())
        assertEquals(0, calls)
        assertTrue(downloads.rows.isEmpty())
        assertFalse(marked(file))
        assertEquals(body.length.toLong(), file.length())
    }

    @Test fun unreadableUtf8IsNotExportedAsPartialText() {
        val file = report()
        val invalid = byteArrayOf(0xc2.toByte())
        file.writeBytes(invalid)
        assertEquals(0, reporter().exportPendingReports())
        assertTrue(downloads.rows.isEmpty())
        assertFalse(marked(file))
        assertArrayEquals(invalid, file.readBytes())
    }

    @Test fun configuredMaskerStillExportsOrdinaryDiagnosticText() {
        val file = report(value = "synthetic diagnosis\npassword=$sample")
        val reporter = CrashReporter(context, SecretRedactor())
        assertEquals(1, reporter.exportPendingReports())
        val body = downloads.rows.single().toString("UTF-8")
        assertTrue(body.contains("synthetic diagnosis"))
        assertFalse(body.contains(sample))
        assertTrue(marked(file))
    }

    @Test fun failedLatestRedactionReturnsNoReport() {
        latest.parentFile!!.mkdirs()
        latest.writeText(sample)
        assertNull(reporter { error("synthetic failure") }.latestReport())
    }

    @Test fun oneUnredactablePendingReportDoesNotBlockAnother() {
        val bad = report()
        val good = report("02", "diagnostic")
        val reporter = reporter { if (it.contains(sample)) error("synthetic failure") else it }
        assertEquals(1, reporter.exportPendingReports())
        assertEquals("diagnostic", downloads.rows.single().toString("UTF-8"))
        assertTrue(marked(good))
        assertFalse(marked(bad))
    }

    @Test fun noUpdatedRowDoesNotClaimSuccessAndCanBeRetried() {
        val file = report(value = "diagnostic")
        downloads.acceptPublish = false
        assertEquals(0, reporter().exportPendingReports())
        assertEquals(1, downloads.discardCount)
        assertFalse(marked(file))
        downloads.acceptPublish = true
        assertEquals(1, reporter().exportPendingReports())
        assertEquals(1, downloads.publishCount)
        assertTrue(marked(file))
    }
}
