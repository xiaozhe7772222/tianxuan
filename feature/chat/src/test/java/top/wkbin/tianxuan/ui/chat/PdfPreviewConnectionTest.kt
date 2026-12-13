// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.ServiceConnection
import java.util.UUID
import java.util.concurrent.Executor
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class PdfPreviewConnectionTest {
    @get:Rule val tmp = TemporaryFolder()

    private class Binding : ContextWrapper(RuntimeEnvironment.getApplication()) {
        val instances = mutableListOf<String>()
        lateinit var request: Intent
        lateinit var connection: ServiceConnection
        var closes = 0

        override fun getApplicationContext(): Context = this

        override fun bindIsolatedService(
            service: Intent, flags: Int, instanceName: String, executor: Executor, conn: ServiceConnection,
        ): Boolean {
            assertEquals(Context.BIND_AUTO_CREATE, flags)
            request = service
            instances += instanceName
            connection = conn
            return true // Simulate waiting for the remote process.
        }

        override fun unbindService(conn: ServiceConnection) {
            assertTrue(conn === connection)
            closes++
        }
    }

    private fun draft(size: Long = 100): PdfDraft {
        val store = DraftAttachmentStore(tmp.newFolder(), tmp.newFolder())
        val id = UUID.randomUUID()
        return PdfDraft(store, "a", id, store.allocate("a", id, "document.pdf"), size)
    }

    @Test fun oversizeFileAndNonIsolatedHostNeverStartRendering() = runBlocking {
        val app = Binding()
        val result = PdfPreviewClient(app, draft(PdfBounds.MAX_BYTES + 1)).use { it.load(0) }
        assertEquals(PdfFrame.LIMIT, result.frame)
        assertTrue(app.instances.isEmpty())
        assertNull(PdfPreviewService().onBind(Intent()))
    }

    @Test fun cancelReleasesConnectionAndNeverTransmitsFileDetailsInTheIntent() = runBlocking {
        val app = Binding()
        val client = PdfPreviewClient(app, draft())
        val waiting = async(start = CoroutineStart.UNDISPATCHED) { client.load(0) }
        assertFalse(waiting.isCompleted)
        assertEquals(PdfPreviewService::class.java.name, app.request.component!!.className)
        assertNull(app.request.extras)
        assertNull(app.request.data)
        assertNull(app.request.clipData)
        waiting.cancelAndJoin()
        assertEquals(1, app.closes)
        client.close()
        assertEquals(1, app.closes)
        assertEquals(PdfFrame.UNAVAILABLE, client.load(0).frame)
        assertEquals(1, app.instances.size)
    }

    @Test fun deadAndRejectedBindingsFailClosedAndUseDistinctInstances() = runBlocking {
        val app = Binding()
        for (i in 0..1) {
            val reader = PdfPreviewClient(app, draft())
            val waiting = async(start = CoroutineStart.UNDISPATCHED) { reader.load(0) }
            val component = app.request.component!!
            if (i == 0) app.connection.onBindingDied(component) else app.connection.onNullBinding(component)
            val result = waiting.await()
            assertEquals(PdfFrame.UNAVAILABLE, result.frame)
            assertNull(result.image)
        }
        assertNotEquals(app.instances[0], app.instances[1])
        assertEquals(2, app.closes)
    }
}
