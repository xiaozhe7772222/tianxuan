package top.wkbin.tianxuan.ui.chat

import android.os.Bundle
import android.os.Parcel
import androidx.lifecycle.SavedStateHandle
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.After
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SavedComposerDraftsTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val ids = MutableStateFlow("")

    @After fun close() = scope.cancel()

    private fun restore(handle: SavedStateHandle): SessionComposerDrafts<String> {
        val saved = SavedComposerDrafts(handle)
        return SessionComposerDrafts(ids, scope, saved.restore(), saved::save, {}, {})
    }

    private fun recreate(handle: SavedStateHandle): SavedStateHandle {
        val parcel = Parcel.obtain()
        try {
            parcel.writeBundle(requireNotNull(handle.get<Bundle>(SavedComposerDrafts.KEY)))
            assertTrue("Avoid a large Binder transaction", parcel.dataSize() < 100_000)
            parcel.setDataPosition(0)
            return SavedStateHandle(mapOf(SavedComposerDrafts.KEY to requireNotNull(parcel.readBundle())))
        } finally {
            parcel.recycle()
        }
    }

    @Test fun migratesLegacyOnceAndRehydratesOnlyTextByOwnerAfterParcelRoundTrip() {
        val handle = SavedStateHandle(mapOf("chat_input_draft" to "旧草稿"))
        val original = restore(handle)
        assertFalse(handle.contains("chat_input_draft"))
        ids.value = "a"
        assertEquals("旧草稿", original.current().content.text)
        original.finish(original.beginImport("a")!!, listOf("must-not-be-saved"))
        original.updatePins("a") { it + "pin" }
        ids.value = "b"
        original.input("😀 second")
        val next = recreate(handle)
        ids.value = ""
        val restored = restore(next)
        assertEquals("b", restored.current().owner)
        assertEquals("😀 second", restored.current().content.text)
        ids.value = "a"
        assertEquals(DraftContent<String>(text = "旧草稿"), restored.current().content)
    }

    @Test fun manyLargeDraftsFitInTheBundleAndKeepForegroundFirst() {
        val handle = SavedStateHandle()
        val drafts = restore(handle)
        repeat(72) {
            ids.value = "owner-$it"
            drafts.input("语".repeat(600) + it)
        }
        val restored = SavedComposerDrafts(recreate(handle)).restore()
        assertEquals("owner-71", restored.selected)
        assertTrue(restored.texts.size in 1..64)
        assertEquals("语".repeat(600) + "71", restored.texts["owner-71"])
        assertFalse(restored.texts.containsKey("owner-0"))
    }

    @Test fun incompleteStateNeverAssignsTextToTheWrongSession() {
        val partial = Bundle().apply {
            putString("owner", "b")
            putStringArrayList("ids", arrayListOf("a", "b"))
            putStringArrayList("texts", arrayListOf("A alone"))
        }
        val recovered = restore(SavedStateHandle(mapOf(SavedComposerDrafts.KEY to partial)))
        assertEquals("b", recovered.current().owner)
        assertEquals("", recovered.current().content.text)
        ids.value = "a"
        assertEquals("A alone", recovered.current().content.text)
    }
}
