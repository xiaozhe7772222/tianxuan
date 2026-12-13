package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.After
import org.junit.Assert.*
import org.junit.Test

class SessionComposerDraftsTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val ids = MutableStateFlow("s1")
    private var snapshot = DraftSnapshot()
    private val released = mutableListOf<String>()
    private var notices = 0

    private fun create() = SessionComposerDrafts<String>(
        ids, scope, snapshot, { snapshot = it }, released::add, { notices++ },
    )

    @After fun close() { scope.cancel() }

    @Test fun switchingProjectsIsolatesInputPinsAndAttachmentPaths() {
        val drafts = create()
        drafts.input("文字一")
        drafts.updatePins("s1") { it + "docs" }
        drafts.finish(drafts.beginImport("s1")!!, listOf("invoice.pdf"))
        ids.value = "s2"
        assertEquals(DraftContent<String>(), drafts.current().content)
        drafts.input("文字二")
        drafts.updatePins("s2") { it + "music" }
        val photo = drafts.beginImport("s2")!!
        ids.value = "s1"
        drafts.finish(photo, listOf("photo.jpeg"))
        assertEquals(DraftContent("文字一", listOf("invoice.pdf"), setOf("docs")), drafts.current().content)
        ids.value = "s2"
        assertEquals(DraftContent("文字二", listOf("photo.jpeg"), setOf("music")), drafts.current().content)
        assertTrue(released.isEmpty())
    }

    @Test fun publicationOnlyHappensForReadyOwnerAndFailuresKeepDraft() {
        val drafts = create()
        drafts.input("retry me")
        val pending = drafts.beginImport("s1")!!
        assertNull(drafts.takeForSend("s1") { error("cannot send while pending") })
        drafts.finish(pending, listOf("private"))
        assertNull(drafts.takeForSend("s2") { error("never publish stale owner") })
        assertNull(drafts.takeForSend("s1") { null })
        assertEquals("retry me", drafts.current().content.text)
        assertEquals(listOf("private"), drafts.current().content.attachments)
        val submitted = drafts.takeForSend("s1") { it.map { "sent" } }
        assertEquals(listOf("sent"), submitted?.attachments)
        assertFalse(drafts.current().canSend)
        drafts.close()
        assertTrue(released.isEmpty())
    }

    @Test fun knowledgeNeverPublishesOrConsumesPendingOrReadyAttachments() {
        val drafts = create()
        val question = "  @kb:#fixture 口令是什么？"
        val path = "/attachments/private.jpg"
        drafts.input(question)
        val warnings = mutableListOf<String>()
        fun submit() = drafts.takeForChat("s1", false, warnings::add) { error("publication must not run") }
        val pending = drafts.beginImport("s1")!!
        assertNull(submit())
        drafts.finish(pending, listOf(path))
        assertNull(submit())
        assertEquals(DraftContent(question, listOf(path)), drafts.current().content)
        assertTrue(released.isEmpty())
        assertEquals(2, warnings.size)
        assertTrue(warnings.all { "附件" in it && path !in it })
        drafts.remove("s1", path)
        assertEquals(DraftContent<String>(question), submit())
    }

    @Test fun knowledgeCannotSteerLiveTaskAndMalformedReferencesStayEditable() {
        val drafts = create()
        val notices = mutableListOf<String>()
        fun submit(running: Boolean) = drafts.takeForChat("s1", running, notices::add) { error("unexpected publish") }
        drafts.input("@kb:#fixture 口令")
        val before = drafts.current()
        assertNull(submit(true))
        assertEquals(before, drafts.current())
        assertTrue("任务" in notices.single())
        for (text in listOf("@kb:", "@kb:x", "@kb:x @kb:y 口令", "@kb:x " + "文".repeat(4001))) {
            drafts.input(text)
            assertNull(submit(false))
            assertEquals(text, drafts.current().content.text)
        }
        drafts.input("普通消息")
        drafts.finish(drafts.beginImport("s1")!!, listOf("ordinary"))
        val normal = drafts.takeForChat("s1", true, notices::add) { it.map { "published" } }
        assertEquals(listOf("published"), normal?.attachments)
    }

    @Test fun staleCallbacksAreBoundToTheRenderedSession() {
        val drafts = create()
        ids.value = "s2"
        drafts.input("keep me")
        drafts.input("late", "s1")
        drafts.updatePins("s1") { setOf("local") }
        assertNull(drafts.takeForSend("s1"))
        assertEquals("keep me", drafts.current().content.text)
        ids.value = "s1"
        assertEquals("late", drafts.current().content.text)
        assertEquals(setOf("local"), drafts.current().content.pins)
    }

    @Test fun busyAndEmptyAreRejectedAndSubmittedFilesNeverDeleted() {
        val drafts = create()
        assertNull(drafts.takeForSend("s1"))
        val a = drafts.beginImport("s1")!!
        val b = drafts.beginImport("s1")!!
        drafts.input("draft")
        assertTrue(drafts.finish(a, listOf("keep-sent-file")))
        assertFalse(drafts.finish(a, listOf("keep-sent-file")))
        assertTrue(drafts.current().processing)
        assertNull(drafts.takeForSend("s1"))
        assertEquals("draft", drafts.current().content.text)
        drafts.finish(b, emptyList())
        assertTrue(drafts.current().canSend)
        assertEquals(listOf("keep-sent-file"), drafts.takeForSend("s1")!!.attachments)
        assertNull(drafts.takeForSend("s1"))
        drafts.discard("s1")
        drafts.close()
        assertTrue(released.isEmpty())
    }

    @Test fun deletingSessionAbortsUnfinishedImportWithoutResurrection() {
        val drafts = create()
        val pending = drafts.beginImport("s1")!!
        drafts.finish(drafts.beginImport("s1")!!, listOf("staged"))
        drafts.input("private")
        drafts.discard("s1")
        assertNull(drafts.beginImport("s1"))
        assertNull(drafts.pendingFiles(pending))
        ids.value = "s2"
        drafts.input("late", "s1")
        assertFalse(drafts.finish(pending, listOf("late")))
        assertFalse(drafts.finish(pending, listOf("late")))
        assertEquals(listOf("staged", "late"), released)
        assertEquals(DraftContent<String>(), drafts.current().content)
        assertFalse("s1" in snapshot.texts)
    }

    @Test fun deletingInactiveSessionDoesNotAffectVisibleDraft() {
        val drafts = create()
        drafts.finish(drafts.beginImport("s1")!!, listOf("x", "y"))
        ids.value = "s2"
        drafts.input("visible")
        drafts.remove("s2", "x")
        assertTrue(released.isEmpty())
        drafts.remove("s1", "x")
        drafts.remove("s1", "x")
        drafts.discard("s1")
        assertEquals("visible", drafts.current().content.text)
        assertEquals(listOf("x", "y"), released)
    }

    @Test fun startupAdoptsOldSingleDraftJustOnce() {
        ids.value = ""
        snapshot = DraftSnapshot(texts = mapOf("" to "legacy"))
        val drafts = create()
        assertEquals("legacy", drafts.current().content.text)
        assertNull(drafts.takeForSend(""))
        assertNull(drafts.beginImport(""))
        ids.value = "s1"
        assertEquals("legacy", drafts.current().content.text)
        ids.value = "s2"
        drafts.input("last first-composition edit", "")
        assertEquals("", drafts.current().content.text)
        ids.value = "s1"
        assertEquals("last first-composition edit", drafts.current().content.text)
        drafts.discard("s1")
        ids.value = "s3"
        drafts.input("stale", "")
        assertEquals("", drafts.current().content.text)
    }

    @Test fun restorationPersistsTextOnlyAndRespectsAlreadyActiveSession() {
        val drafts = create()
        drafts.input("one")
        drafts.finish(drafts.beginImport("s1")!!, listOf("data:image/" + "x".repeat(350_000)))
        ids.value = "s2"
        drafts.input("two")
        drafts.updatePins("s2") { setOf("do-not-restore") }
        assertEquals(mapOf("s1" to "one", "s2" to "two"), snapshot.texts)
        assertEquals("s2", snapshot.selected)
        val restored = create()
        assertEquals("two", restored.current().content.text)
        assertTrue(restored.current().content.pins.isEmpty())
        ids.value = "s1"
        assertEquals("one", restored.current().content.text)
        assertTrue(restored.current().content.attachments.isEmpty())
    }

    @Test fun oversizedTextStaysInMemoryAndDoesNotEvictSmallDrafts() {
        val drafts = create()
        drafts.input("small")
        ids.value = "s2"
        val veryLarge = "📗".repeat(20_000)
        drafts.input(veryLarge)
        drafts.input(veryLarge + "!")
        assertEquals(1, notices)
        assertEquals(mapOf("s1" to "small"), snapshot.texts)
        ids.value = "s1"
        ids.value = "s2"
        assertEquals("$veryLarge!", drafts.current().content.text)
    }

    @Test fun snapshotKeepsRecentlyEditedSessionsWithinParcelBudget() {
        val drafts = create()
        repeat(77) { ids.value = "id$it"; drafts.input("text$it") }
        assertEquals(64, snapshot.texts.size)
        assertFalse("id0" in snapshot.texts)
        ids.value = "id0"
        assertEquals("text0", drafts.current().content.text)
        assertTrue("id0" in snapshot.texts)
        drafts.input("字".repeat(32_000))
        assertTrue(snapshot.texts.entries.sumOf { it.key.length + it.value.length } <= 32_768)
        assertTrue("id0" in snapshot.texts)
    }
}
