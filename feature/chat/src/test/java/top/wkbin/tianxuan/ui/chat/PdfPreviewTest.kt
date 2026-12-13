// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.view.WindowManager
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.fakes.RoboCursor
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog
import top.wkbin.tianxuan.ui.theme.ThemeStyle
import top.wkbin.tianxuan.ui.theme.TianXuanTheme

/** Actual Compose controls and pixel copy with synthetic data, never an external content provider. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "en-rUS-w360dp-h720dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PdfPreviewTest {
    @get:Rule val compose = createComposeRule()
    @get:Rule val tmp = TemporaryFolder()
    private val label = "Preview PDF on device: exam.PDF"
    private var owner by mutableStateOf("a")
    private var closed = 0
    private var created = 0
    private val loads = mutableListOf<Int>()

    private fun attachment(): ChatAttachment {
        val store = DraftAttachmentStore(tmp.newFolder("private"), tmp.newFolder("published"))
        val id = UUID.randomUUID()
        val file = store.allocate("a", id, "exam.PDF").apply { writeText("%PDF-1.7\n") }
        return ChatAttachment(
            id.toString(), "exam.PDF", false, file.length(), Uri.parse("content://ignored/exam"),
            hostFilePath = file.absolutePath, pdfDraft = PdfDraft(store, "a", id, file, file.length()),
        )
    }

    private fun display(glass: Boolean = false, fetch: suspend (Int) -> PdfPage) {
        val item = attachment()
        compose.setContent {
            TianXuanTheme(
                style = if (glass) ThemeStyle.LIQUID_GLASS else ThemeStyle.MATERIAL_YOU,
                darkTheme = glass, dynamicColor = false,
            ) {
                if (item.pdfDraft!!.matches(owner, item)) {
                    PdfPreviewAction(item.pdfDraft, item.name) { _, _ ->
                        created++
                        object : PdfPageReader {
                            override suspend fun load(index: Int): PdfPage {
                                loads += index
                                return fetch(index)
                            }
                            override fun close() { closed++ }
                        }
                    }
                }
            }
        }
    }

    @Test fun pickerProducesADraftCapabilityOnlyUntilExplicitPublication() = runBlocking {
        val context = RuntimeEnvironment.getApplication()
        val uri = Uri.parse("content://synthetic/demo")
        val provider = shadowOf(context.contentResolver)
        val contents = "%PDF-1.7\n".toByteArray()
        var opened = 0
        provider.registerInputStreamSupplier(uri) { opened++; contents.inputStream() }
        provider.setCursor(uri, RoboCursor().apply {
            setColumnNames(listOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE))
            setResults(arrayOf(arrayOf<Any>("exam.PDF", contents.size.toLong())))
        })
        val mount = tmp.newFolder("published")
        val store = DraftAttachmentStore(tmp.newFolder("private"), mount)
        val item = checkNotNull(AttachmentHelper.processUri(context, uri, false, 4096, "a", store))
        assertTrue(item.pdfDraft!!.matches("a", item))
        assertNull(item.base64DataUrl)
        assertTrue(mount.listFiles()!!.isEmpty())
        assertNull(AttachmentHelper.publish(store, "b", listOf(item)))
        val sent = checkNotNull(AttachmentHelper.publish(store, "a", listOf(item))).single()
        assertNull(sent.pdfDraft)
        assertNull(sent.base64DataUrl)
        assertTrue(sent.guestFilePath!!.startsWith("/attachments/chat-"))
        assertEquals(1, opened)
    }

    @Test fun chipCannotOpenAcrossSessionOrAfterPublicationAndDoesNotRemoveOnPreview() {
        val item = attachment()
        val draft = item.pdfDraft!!
        assertFalse(draft.matches("a", item.copy(guestFilePath = "/attachments/a/exam.PDF")))
        assertFalse(draft.matches("a", item.copy(hostFilePath = "/unrelated")))
        assertFalse(draft.matches("a", item.copy(id = "foreign")))
        assertFalse(draft.matches("a", item.copy(isImage = true)))
        assertFalse(draft.matches("a", item.copy(sizeBytes = 2)))
        assertFalse(draft.matches("", item))
        var removed = 0
        compose.setContent {
            MaterialTheme { AttachmentPreviewRow(owner, listOf(item), onRemove = { removed++ }) }
        }
        compose.onNodeWithContentDescription(label).assertIsDisplayed().assertHasClickAction()
        compose.runOnIdle { owner = "b" }
        compose.onNodeWithContentDescription(label).assertDoesNotExist()
        compose.runOnIdle { assertEquals(0, removed); owner = "a" }
        compose.onNodeWithContentDescription("Remove attachment").performClick()
        compose.runOnIdle { assertEquals(1, removed) }
    }

    private fun assertSecure() {
        val window = checkNotNull(ShadowDialog.getLatestDialog().window)
        assertTrue(window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE != 0)
    }

    @Test fun explicitNavigationKeepsOnePageAndDoesNotRerenderWhenZooming() {
        display { index ->
            val page = Bitmap.createBitmap(300, 400, Bitmap.Config.ARGB_8888)
            page.eraseColor(Color.WHITE)
            val canvas = Canvas(page)
            canvas.drawText("Page ${index + 1}", 20f, 72f, Paint().apply { color = Color.BLACK; textSize = 32f })
            PdfPage(PdfFrame(2, 300, 400), page)
        }
        compose.runOnIdle { assertEquals(0, created); assertTrue(loads.isEmpty()) }
        compose.onNodeWithContentDescription(label).performClick()
        compose.onNodeWithContentDescription("Page 1 of 2").assertIsDisplayed()
        compose.runOnIdle { assertSecure() }
        compose.onNodeWithContentDescription("Previous page").assertIsNotEnabled()
        compose.onNodeWithContentDescription("Enlarge page").performClick()
        compose.onNodeWithContentDescription("Fit page").assertIsEnabled().performClick()
        compose.onNodeWithContentDescription("Next page").performClick()
        compose.onNodeWithContentDescription("Page 2 of 2").assertIsDisplayed()
        compose.onNodeWithContentDescription("Page 1 of 2").assertDoesNotExist()
        compose.runOnIdle { assertSecure() }
        compose.onNodeWithContentDescription("Next page").assertIsNotEnabled()
        compose.onNodeWithContentDescription("Previous page").performClick()
        compose.onNodeWithContentDescription("Close").performClick()
        compose.runOnIdle {
            assertEquals(listOf(0, 1, 0), loads)
            assertEquals(1, created)
            assertEquals(1, closed)
        }
    }

    @Test @Config(qualifiers = "en-rUS-w960dp-h700dp-land-xhdpi")
    fun glassTabletFitsWholePageAtOpenAndUsesSecureWindow() {
        display(glass = true) {
            PdfPage(PdfFrame(2, 300, 400), Bitmap.createBitmap(300, 400, Bitmap.Config.ARGB_8888))
        }
        compose.onNodeWithContentDescription(label).performClick()
        val page = compose.onNodeWithContentDescription("Page 1 of 2").assertIsDisplayed().fetchSemanticsNode()
        val next = compose.onNodeWithContentDescription("Next page").assertIsDisplayed().fetchSemanticsNode()
        assertTrue(page.boundsInRoot.bottom <= next.boundsInRoot.top)
        assertTrue(page.size.width > 0 && page.size.height > 0)
        assertTrue(page.size.height - page.boundsInRoot.height <= 1)
        assertTrue(page.size.width - page.boundsInRoot.width <= 1)
        compose.runOnIdle { assertSecure() }
    }

    @Test fun switchCancelsInFlightReadAndDoesNotReopenWhenReturningToDraft() {
        var cancelled = false
        display {
            try {
                awaitCancellation()
            } finally {
                cancelled = true
            }
        }
        compose.onNodeWithContentDescription(label).performClick()
        compose.onNodeWithText("Opening page 1…").assertIsDisplayed()
        compose.runOnIdle { owner = "b" }
        compose.onNodeWithText("Opening page 1…").assertDoesNotExist()
        compose.runOnIdle { assertTrue(cancelled); assertEquals(1, closed); owner = "a" }
        compose.onNodeWithContentDescription(label).assertIsDisplayed()
        compose.runOnIdle { assertEquals(1, created) }
    }

    @Test @Config(qualifiers = "zh-rCN-w320dp-h640dp-xhdpi")
    fun passwordAndMalformedFileFailuresStayLocalWithoutPageControls() {
        val statuses = listOf(PdfFrame.LOCKED, PdfFrame.INVALID, PdfFrame.LIMIT, PdfFrame.UNAVAILABLE)
        display { PdfPage(statuses[created - 1]) }
        for (message in listOf("此 PDF 需要密码", "无法读取 PDF", "预览最多支持", "本机预览暂不可用")) {
            compose.onNodeWithContentDescription("在本机预览 PDF：exam.PDF").performClick()
            compose.onNodeWithText(message, substring = true).assertIsDisplayed()
            compose.onNodeWithContentDescription("下一页").assertDoesNotExist()
            compose.onNodeWithContentDescription("关闭").performClick()
        }
        compose.runOnIdle { assertEquals(4, closed) }
    }

    @Test fun descriptorValidationAndCancellationNeverLeakOpenFiles() {
        val file = tmp.newFile("draft.pdf")
        fun readOnly() = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
        fun reject() {
            val descriptor = readOnly()
            val fd = descriptor.fileDescriptor
            assertNull(descriptor.usePdf { error("Rejected input reached rendering") })
            assertFalse(fd.valid())
        }
        file.writeText("no")
        reject()
        file.writeText("<html>not a PDF</html>")
        reject()
        file.writeText("%PDF-1.7\n")
        RandomAccessFile(file, "rw").use { it.setLength(PdfBounds.MAX_BYTES + 1) }
        reject()
        file.writeText("%PDF-1.7\n")
        val descriptor = readOnly()
        val fd = descriptor.fileDescriptor
        assertEquals(7, descriptor.usePdf { 7 })
        assertFalse(fd.valid())
        val cancelled = readOnly()
        val cancelledFd = cancelled.fileDescriptor
        org.junit.Assert.assertThrows(CancellationException::class.java) {
            cancelled.usePdf<Unit> { throw CancellationException() }
        }
        assertFalse(cancelledFd.valid())
    }

    @Test fun copiedPixelsUseOnlyHostBoundedMemory() {
        val capacity = PdfBounds.BUFFER_BYTES
        val ok = PdfFrame(1, 40, 40)
        fun reject(frame: PdfFrame, bytes: Int = capacity) {
            assertNull(decodePdfPage(frame, 0, bytes) { error("Unsafe buffer reached the copy step") }.image)
        }
        reject(ok, 64)
        reject(ok, Int.MAX_VALUE)
        reject(PdfFrame(1, Int.MAX_VALUE, Int.MAX_VALUE))
        reject(PdfFrame(1, 1600, 1600))
        val image = Bitmap.createBitmap(40, 40, Bitmap.Config.ARGB_8888)
        image.eraseColor(Color.BLUE)
        val bytes = ByteBuffer.allocateDirect(capacity)
        image.copyPixelsToBuffer(bytes)
        bytes.rewind()
        val result = decodePdfPage(ok, 0, bytes.capacity()) { it.copyPixelsFromBuffer(bytes) }
        assertEquals(Color.BLUE, result.image!!.getPixel(20, 20))
        assertEquals(40 * 40 * 4, result.image.byteCount)
        lateinit var released: Bitmap
        org.junit.Assert.assertThrows(CancellationException::class.java) {
            decodePdfPage(ok, 0, capacity) { released = it; throw CancellationException() }
        }
        assertTrue(released.isRecycled)
    }
}
