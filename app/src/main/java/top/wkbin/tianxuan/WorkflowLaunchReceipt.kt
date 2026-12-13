// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan

import android.content.Intent
import android.os.Bundle
import top.wkbin.tianxuan.core.common.navigation.AppNavigationTarget.WorkflowRun
import top.wkbin.tianxuan.core.common.navigation.GlobalNavigationBus
import top.wkbin.tianxuan.service.WorkflowForegroundService

/**
 * A notification tap opens a view, not a workflow execution. Android can recreate
 * the host with its original launch intent even after a later onNewIntent. Keep
 * only those two possible identities, and preserve a tap still waiting for the UI.
 */
internal class WorkflowLaunchReceipt(private val navigation: () -> GlobalNavigationBus) {
    private var original: WorkflowRun? = null
    private var latest: WorkflowRun? = null

    fun create(intent: Intent?, saved: Bundle?) {
        val incoming = intent?.workflow()
        original = saved?.target(ORIGINAL)
        latest = saved?.target(LATEST)
        val history = intent != null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (incoming != null && incoming != original && incoming != latest && !history) {
            original = incoming
            deliver(incoming)
            return
        }
        // An unrelated deep link is never a request to restore a workflow screen.
        if (incoming == null && intent?.action != Intent.ACTION_MAIN) return
        val pending = latest ?: return
        if (saved?.getBoolean(PENDING) == true && navigation().events.replayCache.isEmpty()) {
            deliver(pending)
        }
    }

    fun newIntent(intent: Intent) {
        // This callback is a fresh delivery, even for the same execution ID.
        intent.workflow()?.let(::deliver)
    }

    fun save(state: Bundle) {
        original?.let { state.putString(ORIGINAL, it.executionId) }
        latest?.let {
            state.putString(LATEST, it.executionId)
            state.putBoolean(PENDING, navigation().events.replayCache.lastOrNull() == it)
        }
    }

    private fun deliver(target: WorkflowRun) {
        latest = target
        navigation().navigateTo(target)
    }

    private fun Intent.workflow(): WorkflowRun? =
        if (action == WorkflowForegroundService.ACTION_OPEN_RUN) {
            WorkflowRun(getStringExtra(WorkflowForegroundService.EXTRA_EXECUTION_ID))
        } else null

    // A workflow route with no execution ID is valid. No saved key is different.
    private fun Bundle.target(key: String): WorkflowRun? =
        if (containsKey(key)) WorkflowRun(getString(key)) else null

    private companion object {
        const val ORIGINAL = "tianxuan.workflow.original"
        const val LATEST = "tianxuan.workflow.latest"
        const val PENDING = "tianxuan.workflow.pending"
    }
}
