// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.app.Service
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import android.os.ParcelFileDescriptor
import android.os.Process
import android.os.RemoteException
import android.os.SharedMemory

/** Non-exported, isolated UID. No path, URI, provider, permissions, or network in this process. */
class PdfPreviewService : Service() {
    override fun onBind(intent: Intent): IBinder? = if (Process.isIsolated()) RasterBinder() else null
}

internal const val PDF_PROTOCOL = "top.wkbin.tianxuan.pdf.preview.v1"

/** One-way calls on the binder thread pool. A native failure cannot take the chat process down. */
private class RasterBinder : Binder() {
    override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
        if (code != IBinder.FIRST_CALL_TRANSACTION) return super.onTransact(code, data, reply, flags)
        data.enforceInterface(PDF_PROTOCOL)
        val callback = data.readStrongBinder() ?: return false
        val index = data.readInt()
        val frame = try {
            ParcelFileDescriptor.CREATOR.createFromParcel(data).use { input ->
                SharedMemory.CREATOR.createFromParcel(data).use { output ->
                    require(data.dataAvail() == 0)
                    raster(input, index, output)
                }
            }
        } catch (_: SecurityException) {
            PdfFrame.LOCKED
        } catch (_: OutOfMemoryError) {
            PdfFrame.UNAVAILABLE
        } catch (_: Exception) {
            PdfFrame.INVALID
        }
        val response = Parcel.obtain()
        try {
            response.writeInterfaceToken(PDF_PROTOCOL)
            response.writeInt(frame.pages)
            response.writeInt(frame.width)
            response.writeInt(frame.height)
            callback.transact(IBinder.FIRST_CALL_TRANSACTION, response, null, IBinder.FLAG_ONEWAY)
        } catch (_: RemoteException) {
            // Owner closed the preview. Nothing to store, retry or publish.
        } finally {
            response.recycle()
        }
        return true
    }

    private fun raster(input: ParcelFileDescriptor, index: Int, output: SharedMemory): PdfFrame {
        require(input.statSize in 5..PdfBounds.MAX_BYTES && index in 0 until PdfBounds.MAX_PAGES)
        require(output.size == PdfBounds.BUFFER_BYTES)
        PdfRenderer(input).use { pdf ->
            if (pdf.pageCount > PdfBounds.MAX_PAGES) return PdfFrame.LIMIT
            require(index in 0 until pdf.pageCount)
            pdf.openPage(index).use { page ->
                val frame = PdfBounds.fit(pdf.pageCount, page.width, page.height)
                if (!frame.valid(index)) return PdfFrame.LIMIT
                val bitmap = Bitmap.createBitmap(frame.width, frame.height, Bitmap.Config.ARGB_8888)
                try {
                    bitmap.eraseColor(Color.WHITE)
                    page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    val pixels = output.mapReadWrite()
                    try {
                        bitmap.copyPixelsToBuffer(pixels)
                    } finally {
                        SharedMemory.unmap(pixels)
                    }
                    return frame
                } finally {
                    bitmap.recycle()
                }
            }
        }
    }
}
