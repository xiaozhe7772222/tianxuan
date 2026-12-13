package top.wkbin.tianxuan.ui.chat

import java.io.File
import java.nio.file.Files
import java.util.UUID
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DraftAttachmentStoreTest {
    @get:Rule val tmp = TemporaryFolder()
    private val root get() = File(tmp.root, "private")
    private val mount get() = File(tmp.root, "mount")
    private fun DraftAttachmentStore.stage(owner: String, text: String) =
        allocate(owner, UUID.randomUUID(), "report.txt").apply { writeText(text) }

    @Test fun unsentFilesArePrivateAndOnlySubmittedBatchIsVisible() {
        val store = DraftAttachmentStore(root, mount)
        val first = store.stage("a", "first")
        val second = store.stage("a", "second")
        val elsewhere = store.stage("b", "other")
        assertEquals(0, mount.listFiles()!!.size)
        val published = store.publish("a", listOf(first, second))!!
        assertFalse(first.exists())
        assertFalse(second.exists())
        assertEquals("first", File(published, first.name).readText())
        assertEquals("second", File(published, second.name).readText())
        assertEquals("other", elsewhere.readText())
        store.release(File(published, first.name))
        assertTrue(File(published, first.name).exists())
        val nextDraft = store.stage("a", "later")
        assertEquals("later", nextDraft.readText())
        assertEquals(1, mount.listFiles()!!.size)
    }

    @Test fun failedOrMismatchedBatchHasNoPartiallyPublishedFiles() {
        val store = DraftAttachmentStore(root, mount)
        val first = store.stage("a", "first")
        val second = store.stage("a", "second")
        val other = store.stage("b", "other")
        assertNull(store.publish("a", listOf(first)))
        assertNull(store.publish("a", listOf(first, first)))
        assertNull(store.publish("b", listOf(first, second)))
        assertNull(store.publish("a", listOf(first, other)))
        second.delete()
        assertNull(store.publish("a", listOf(first, second)))
        assertTrue(first.isFile)
        assertEquals(0, mount.listFiles()!!.size)
        assertNotNull(store.publish("a", listOf(first)))
    }

    @Test fun processCleanupNeverTouchesCurrentOrSentMedia() {
        val old = DraftAttachmentStore(root, mount, UUID.randomUUID())
        val sent = old.stage("a", "sent")
        val batch = old.publish("a", listOf(sent))!!
        val abandoned = old.stage("b", "process death")
        val unrelated = File(abandoned.parentFile, "unknown").apply { writeText("preserve") }
        val now = DraftAttachmentStore(root, mount)
        val active = now.stage("b", "live")
        val sibling = DraftAttachmentStore(root, mount)
        sibling.cleanAbandoned()
        sibling.cleanAbandoned()
        assertFalse(abandoned.exists())
        assertEquals("preserve", unrelated.readText())
        assertEquals("live", active.readText())
        assertEquals("sent", File(batch, sent.name).readText())
    }

    @Test fun stageNeverAcceptsPathComponentsAndIgnoresForeignReleases() {
        val store = DraftAttachmentStore(root, mount)
        val file = tmp.newFile("original.txt")
        store.release(file)
        assertTrue(file.exists())
        assertThrows(IllegalArgumentException::class.java) { store.allocate("a", UUID.randomUUID(), "../target") }
        assertThrows(IllegalArgumentException::class.java) { store.allocate("", UUID.randomUUID(), "ok") }
    }

    @Test fun symlinksDoNotPublishOrLeadSweepOutsideStaging() {
        val store = DraftAttachmentStore(root, mount, UUID.randomUUID())
        val file = store.stage("a", "existing")
        val outside = tmp.newFolder("external")
        val other = File(outside, UUID.randomUUID().toString() + "_other.txt").apply { writeText("protected") }
        val link = File(file.parentFile, UUID.randomUUID().toString() + "_link.txt")
        Files.createSymbolicLink(link.toPath(), other.toPath())
        val dirLink = File(file.parentFile!!.parentFile, UUID.randomUUID().toString())
        Files.createSymbolicLink(dirLink.toPath(), outside.toPath())
        assertNull(store.publish("a", listOf(file, link)))
        DraftAttachmentStore(root, mount).cleanAbandoned()
        assertFalse(file.exists())
        assertEquals("protected", other.readText())
        assertTrue(Files.isSymbolicLink(link.toPath()))
        assertTrue(Files.isSymbolicLink(dirLink.toPath()))
    }
}
