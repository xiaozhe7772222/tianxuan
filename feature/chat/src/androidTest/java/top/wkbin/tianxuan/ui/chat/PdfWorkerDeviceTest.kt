// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.graphics.Color
import android.graphics.pdf.PdfDocument
import android.system.Os
import android.system.OsConstants
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Device-only: Robolectric does not provide Pdfium or isolated binder processes. */
class PdfWorkerDeviceTest {
    @Test fun twoSyntheticPagesCrossTheRealIsolatedBinderWithoutPublishing() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val parent = File(context.noBackupFilesDir, "pdf-test-${UUID.randomUUID()}")
        val mount = File(parent, "mount")
        val store = DraftAttachmentStore(parent, mount)
        val id = UUID.randomUUID()
        val file = store.allocate("test", id, "sample.pdf")
        try {
            val pdf = PdfDocument()
            try {
                for ((i, color) in listOf(Color.RED, Color.BLUE).withIndex()) {
                    val page = pdf.startPage(PdfDocument.PageInfo.Builder(300, 400, i + 1).create())
                    page.canvas.drawColor(color)
                    pdf.finishPage(page)
                }
                file.outputStream().use { pdf.writeTo(it) }
            } finally {
                pdf.close()
            }
            val original = file.readBytes()
            val source = PdfDraft(store, "test", id, file, file.length())
            source.open().use {
                val flags = Os.fcntlInt(it.fileDescriptor, OsConstants.F_GETFL, 0)
                assertEquals(OsConstants.O_RDONLY, flags and OsConstants.O_ACCMODE)
            }
            withContext(Dispatchers.Main) {
                PdfPreviewClient(context, source).use { reader ->
                    for ((i, color) in listOf(Color.RED, Color.BLUE).withIndex()) {
                        val result = reader.load(i)
                        assertEquals(PdfFrame(2, 1200, 1600), result.frame)
                        val image = checkNotNull(result.image)
                        assertEquals(color, image.getPixel(image.width / 2, image.height / 2))
                        image.recycle()
                    }
                }
            }
            assertTrue(original.contentEquals(file.readBytes()))
            assertTrue(mount.listFiles()!!.isEmpty())
            file.writeText("%PDF-1.4\ntruncated")
            withContext(Dispatchers.Main) {
                PdfPreviewClient(context, PdfDraft(store, "test", id, file, file.length())).use {
                    assertTrue(it.load(0).image == null)
                }
            }
        } finally {
            parent.deleteRecursively()
        }
    }
}
