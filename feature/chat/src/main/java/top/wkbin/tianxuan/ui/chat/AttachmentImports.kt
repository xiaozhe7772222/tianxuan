// SPDX-License-Identifier: GPL-3.0
// TianXuan, 2026-12-13. Based on the import ownership and budget design in
// TaiXu v1.18.0 (ComposerAttachmentActions.kt, AttachmentSelectionBudget.kt).
package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.core.common.files.BoundedStreamCopy

internal data class ImportSize(val bytes: Long, val encodedChars: Int = 0)

internal data class ImportSummary(val failed: Int, val limited: Int)

/** Serializing batches also bounds peak bitmap memory when two pickers return together. */
internal class AttachmentImports<U, A>(
    private val scope: CoroutineScope,
    private val drafts: SessionComposerDrafts<A>,
    private val ownerExists: suspend (String) -> Boolean,
    private val size: (A) -> ImportSize,
    private val copy: suspend (U, Boolean, Long, String) -> A?,
    private val release: (A) -> Unit,
    private val notify: (ImportSummary) -> Unit,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) {
    private val serial = Mutex()

    private suspend fun validOwner(owner: String, count: Int): Boolean {
        return try {
            ownerExists(owner)
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            if (drafts.current().owner == owner) notify(ImportSummary(count, 0))
            false
        }
    }

    fun picked(uris: List<U>, image: Boolean, owner: String) {
        if (uris.isEmpty() || !scope.isActive) return
        val lease = drafts.beginImport(owner) ?: return
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            val staged = mutableListOf<A>()
            try {
                serial.withLock {
                    // The picker may outlive the process and its in-memory deletion set.
                    if (!scope.isActive || !validOwner(owner, uris.size)) return@withLock
                    val existing = drafts.pendingFiles(lease) ?: return@withLock
                    val open = (MAX_FILES - existing.size).coerceAtLeast(0)
                    val all = drafts.allPendingFiles().map(size)
                    var bytesLeft = MAX_BYTES - all.sumOf { it.bytes }
                    var encodedLeft = MAX_ENCODED - all.sumOf { it.encodedChars.toLong() }
                    var failed = 0
                    var limited = (uris.size - open).coerceAtLeast(0)
                    withContext(io) {
                        for (uri in uris.take(open)) {
                            currentCoroutineContext().ensureActive()
                            if (bytesLeft <= 0 || image && encodedLeft <= 0) {
                                limited++
                                continue
                            }
                            val limit = minOf(bytesLeft, BoundedStreamCopy.DEFAULT_MAX_ATTACHMENT_BYTES)
                            val file = try {
                                copy(uri, image, limit, owner)
                            } catch (cancelled: CancellationException) {
                                throw cancelled
                            } catch (_: top.wkbin.tianxuan.core.common.files.PayloadTooLargeException) {
                                limited++
                                continue
                            } catch (_: Exception) {
                                null
                            }
                            if (file == null) {
                                failed++
                                continue
                            }
                            val info = size(file)
                            if (info.bytes !in 0..limit || info.encodedChars.toLong() !in 0..encodedLeft) {
                                release(file)
                                limited++
                                continue
                            }
                            bytesLeft -= info.bytes
                            encodedLeft -= info.encodedChars
                            staged += file
                        }
                    }
                    currentCoroutineContext().ensureActive()
                    if (!validOwner(owner, uris.size)) return@withLock
                    val accepted = drafts.finish(lease, staged)
                    if (accepted && drafts.current().owner == owner && (failed > 0 || limited > 0)) {
                        notify(ImportSummary(failed, limited))
                    }
                }
            } finally {
                // Cancellation can land after IO completed but before dispatch back to Main.
                if (!lease.done) {
                    drafts.finish(lease, emptyList())
                    staged.forEach(release)
                }
            }
        }
    }

    private companion object {
        const val MAX_FILES = 9
        const val MAX_BYTES = 300L * 1024 * 1024
        const val MAX_ENCODED = 24L * 1024 * 1024
    }
}
