// SPDX-License-Identifier: GPL-3.0
// TianXuan, 2026-12-13; adapted from the startup coordination in TaiXu v1.18.0.
// Serialize mutations rather than cancelling a partially persisted new session.
package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

internal class ChatSessionNavigation(
    private val scope: CoroutineScope,
    private val session: StateFlow<String>,
    private val onError: () -> Unit,
) {
    private val serialized = Mutex()
    private var pending = 0
    private var explicitlySelected = false
    private val loading = MutableStateFlow(false)
    val busy = loading.asStateFlow()

    fun restore(find: suspend () -> String?, load: suspend (String?) -> Unit) = enqueue {
        if (explicitlySelected || session.value.isNotBlank()) return@enqueue
        val target = find()
        if (!explicitlySelected && session.value.isBlank()) load(target)
    }

    fun select(action: suspend () -> Unit) {
        explicitlySelected = true
        enqueue(action)
    }

    /** A rename or deletion is not a request to choose the foreground session. */
    fun mutate(action: suspend () -> Unit) = enqueue(action)

    private fun enqueue(action: suspend () -> Unit) {
        if (!scope.isActive) return
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            pending++
            loading.value = true
            try {
                serialized.withLock { if (scope.isActive) action() }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                onError()
            } finally {
                pending--
                loading.value = pending != 0
            }
        }
    }
}
