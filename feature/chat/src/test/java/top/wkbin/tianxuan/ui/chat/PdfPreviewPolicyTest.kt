// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import java.io.File
import java.nio.file.Files
import java.util.UUID
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class PdfPreviewPolicyTest {
    @get:Rule val tmp = TemporaryFolder()

    @Test fun stageRequiresExactOwnerIdInstanceAndUnpublishedRegularFile() {
        val root = tmp.newFolder("private")
        val mount = tmp.newFolder("mount")
        val store = DraftAttachmentStore(root, mount)
        val sibling = DraftAttachmentStore(root, mount)
        val id = UUID.randomUUID()
        val file = store.allocate("a", id, "report.pdf").apply { writeText("%PDF-") }
        assertTrue(store.isStaged("a", id, file))
        assertFalse(store.isStaged("b", id, file))
        assertFalse(store.isStaged("", id, file))
        assertFalse(store.isStaged("a", UUID.randomUUID(), file))
        assertFalse(sibling.isStaged("a", id, file))
        val batch = store.publish("a", listOf(file))!!
        assertFalse(store.isStaged("a", id, file))
        assertFalse(store.isStaged("a", id, File(batch, file.name)))
    }

    @Test fun symlinkFileAndRedirectedDraftDirectoriesCannotBecomeAPreview() {
        val store = DraftAttachmentStore(tmp.newFolder("private"), tmp.newFolder("mount"))
        val id = UUID.randomUUID()
        val file = store.allocate("a", id, "book.pdf")
        val other = tmp.newFolder("outside")
        val target = File(other, file.name).apply { writeText("%PDF-1.7") }
        Files.createSymbolicLink(file.toPath(), target.toPath())
        assertFalse(store.isStaged("a", id, file))
        Files.delete(file.toPath())
        val draft = file.parentFile!!
        Files.delete(draft.toPath())
        Files.createSymbolicLink(draft.toPath(), other.toPath())
        assertFalse(store.isStaged("a", id, file))
        Files.delete(draft.toPath())
    }

    @Test fun pageFitCapsBothEdgesAndTotalPixelsWithoutOverflowOrDistortion() {
        for (w in listOf(1, 300, 612, 842, 1000, 14_400)) {
            for (h in listOf(1, 400, 595, 792, 1000, 14_400)) {
                val frame = PdfBounds.fit(500, w, h)
                if (maxOf(w, h) > 16 * minOf(w, h)) {
                    assertEquals(PdfFrame.LIMIT, frame)
                    continue
                }
                assertTrue(frame.valid(499))
                assertTrue(frame.width * frame.height * 4 <= PdfBounds.BUFFER_BYTES)
                assertTrue(kotlin.math.abs(frame.width * h - frame.height * w) <= maxOf(w, h))
            }
        }
        assertEquals(PdfFrame(2, 1200, 1600), PdfBounds.fit(2, 300, 400))
    }

    @Test fun invalidNativeMetadataCannotDriveHostAllocations() {
        for (bad in listOf(Int.MIN_VALUE, -1, 0, 14_401, Int.MAX_VALUE)) {
            assertEquals(PdfFrame.LIMIT, PdfBounds.fit(1, 612, bad))
            assertEquals(PdfFrame.LIMIT, PdfBounds.fit(1, bad, 612))
            assertFalse(PdfFrame(1, bad, 1024).valid(0))
            assertFalse(PdfFrame(1, 1024, bad).valid(0))
            assertFalse(PdfFrame(bad, 900, 900).valid(0))
        }
        assertEquals(PdfFrame.LIMIT, PdfBounds.fit(501, 1000, 1000))
        assertFalse(PdfFrame(1, 1600, 1600).valid(0))
        assertFalse(PdfFrame(1, 200, 200).valid(1))
        assertFalse(PdfFrame(1, 200, 200).valid(-1))
        assertFalse(PdfFrame(1, 200, 1).valid(0))
    }
}
