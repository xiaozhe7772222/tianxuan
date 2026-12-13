// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.graphics.Bitmap
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import android.os.ParcelFileDescriptor
import android.os.SharedMemory
import android.system.OsConstants
import java.io.Closeable
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

internal data class PdfPage(val frame: PdfFrame, val image: Bitmap? = null)

internal interface PdfPageReader : Closeable {
    suspend fun load(index: Int): PdfPage
}

/** One isolated service instance per open dialog, never reused for a different file or session. */
internal class PdfPreviewClient(context: Context, private val source: PdfDraft) : PdfPageReader, ServiceConnection {
    private val app = context.applicationContext
    private val ready = CompletableDeferred<IBinder?>()
    private val disconnected = CompletableDeferred<Unit>()
    private var requested = false

    override fun onServiceConnected(name: ComponentName, service: IBinder) {
        ready.complete(service)
    }

    private fun unavailable() {
        ready.complete(null)
        disconnected.complete(Unit)
    }

    override fun onBindingDied(name: ComponentName) = unavailable()
    override fun onServiceDisconnected(name: ComponentName) = unavailable()
    override fun onNullBinding(name: ComponentName) = unavailable()

    /** Main thread: bound only by the explicit preview UI. No automatic outside viewer fallback. */
    override suspend fun load(index: Int): PdfPage {
        if (source.tooLarge) return PdfPage(PdfFrame.LIMIT)
        if (disconnected.isCompleted) return PdfPage(PdfFrame.UNAVAILABLE)
        val result = try {
            withTimeoutOrNull(12_000L) {
                if (!requested) {
                    requested = true
                    val instance = UUID.randomUUID().toString().replace("-", "")
                    check(app.bindIsolatedService(
                        Intent(app, PdfPreviewService::class.java), Context.BIND_AUTO_CREATE,
                        instance, app.mainExecutor, this@PdfPreviewClient,
                    ))
                }
                val worker = ready.await()
                if (worker == null || disconnected.isCompleted) return@withTimeoutOrNull null
                withContext(Dispatchers.IO) {
                    currentCoroutineContext().ensureActive()
                    val input = try {
                        source.open()
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Exception) {
                        return@withContext PdfPage(PdfFrame.INVALID)
                    }
                    input.usePdf { descriptor ->
                        SharedMemory.create("tx-preview", PdfBounds.BUFFER_BYTES).use { output ->
                            currentCoroutineContext().ensureActive()
                            check(output.setProtect(OsConstants.PROT_READ or OsConstants.PROT_WRITE))
                            val response = RenderResponse()
                            request(worker, response, descriptor, index, output)
                            val frame = select {
                                response.frame.onAwait { it }
                                disconnected.onAwait { PdfFrame.UNAVAILABLE }
                            }
                            currentCoroutineContext().ensureActive()
                            readPage(output, frame, index)
                        }
                    } ?: PdfPage(PdfFrame.INVALID)
                }
            }
        } catch (e: CancellationException) {
            close()
            throw e
        } catch (_: OutOfMemoryError) {
            null
        } catch (_: Exception) {
            null
        }
        // Unbind after a timeout/crash/rejection too, even while the error message stays visible.
        if (result?.image == null) close()
        return result ?: PdfPage(PdfFrame.UNAVAILABLE)
    }

    private fun request(worker: IBinder, response: IBinder, input: ParcelFileDescriptor, index: Int, output: SharedMemory) {
        val data = Parcel.obtain()
        try {
            data.writeInterfaceToken(PDF_PROTOCOL)
            data.writeStrongBinder(response)
            data.writeInt(index)
            input.writeToParcel(data, 0)
            output.writeToParcel(data, 0)
            check(worker.transact(IBinder.FIRST_CALL_TRANSACTION, data, null, IBinder.FLAG_ONEWAY))
        } finally {
            data.recycle()
        }
    }

    override fun close() {
        unavailable()
        if (!requested) return
        requested = false
        try {
            app.unbindService(this)
        } catch (_: IllegalArgumentException) {
            // A failed bind may not have registered a connection.
        }
    }
}

/** The worker can send three integers only. It cannot select the host's buffer or allocation size. */
private class RenderResponse : Binder() {
    val frame = CompletableDeferred<PdfFrame>()
    override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
        if (code != IBinder.FIRST_CALL_TRANSACTION) return super.onTransact(code, data, reply, flags)
        data.enforceInterface(PDF_PROTOCOL)
        if (data.dataAvail() != 12) return false
        frame.complete(PdfFrame(data.readInt(), data.readInt(), data.readInt()))
        return true
    }
}

internal fun readPage(output: SharedMemory, frame: PdfFrame, index: Int): PdfPage =
    decodePdfPage(frame, index, output.size) { bitmap ->
        check(output.setProtect(OsConstants.PROT_READ))
        val pixels = output.mapReadOnly()
        try {
            bitmap.copyPixelsFromBuffer(pixels)
        } finally {
            SharedMemory.unmap(pixels)
        }
    }

/** Reject invalid replies before either allocating a bitmap or mapping the shared buffer. */
internal inline fun decodePdfPage(frame: PdfFrame, index: Int, capacity: Int, copy: (Bitmap) -> Unit): PdfPage {
    if (!frame.valid(index) || capacity != PdfBounds.BUFFER_BYTES) {
        return PdfPage(when (frame) {
            PdfFrame.LIMIT, PdfFrame.LOCKED, PdfFrame.UNAVAILABLE -> frame
            else -> PdfFrame.INVALID
        })
    }
    val bitmap = Bitmap.createBitmap(frame.width, frame.height, Bitmap.Config.ARGB_8888)
    var copied = false
    try {
        copy(bitmap)
        copied = true
        return PdfPage(frame, bitmap)
    } finally {
        if (!copied) bitmap.recycle()
    }
}
