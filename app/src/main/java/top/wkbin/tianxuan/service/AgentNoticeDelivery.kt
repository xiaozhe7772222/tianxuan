// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.service

import android.Manifest
import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Process-local delivery state, independent of task result and approval state. */
internal object AgentNoticeDelivery {
    const val CHANNEL_ID = "tianxuan-agent-v5"
    const val PRIMARY_NOTIFICATION_ID = 2001
    const val SESSION_NOTIFICATION_ID = 2002
    private const val PREFIX = "tianxuan-agent:"
    private const val TAG = "AgentNoticeDelivery"

    enum class Problem { DISABLED, FAILED, TIMED_OUT }
    private val lastProblem = MutableStateFlow<Problem?>(null)
    val problem = lastProblem.asStateFlow()

    fun report(issue: Problem?) {
        lastProblem.value = issue
    }

    fun sessionTag(id: String): String = PREFIX + id

    /** Preserve the app's visible-only start policy on both sides of API 33. */
    fun canStart(context: Context): Boolean {
        val enabled = try {
            val manager = context.getSystemService(NotificationManager::class.java)
            (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
                context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) &&
                manager.areNotificationsEnabled() &&
                manager.getNotificationChannel(CHANNEL_ID)?.importance != NotificationManager.IMPORTANCE_NONE
        } catch (error: Exception) {
            Log.w(TAG, "检查通知权限失败", error)
            report(Problem.FAILED)
            return false
        }
        if (!enabled) report(Problem.DISABLED)
        return enabled
    }

    /**
     * Called on the main thread before any current owner can publish. System cards may
     * survive process death without onDestroy. Never remove a completion or another
     * feature's card, and never infer an operation result from a leftover notification.
     */
    fun clearOrphanedProgress(context: Context) {
        try {
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.activeNotifications.forEach { card ->
                val ownSlot = (card.id == PRIMARY_NOTIFICATION_ID && card.tag == null) ||
                    (card.id == SESSION_NOTIFICATION_ID && card.tag?.startsWith(PREFIX) == true)
                if (ownSlot && card.notification.channelId == CHANNEL_ID &&
                    card.notification.flags and Notification.FLAG_ONGOING_EVENT != 0
                ) {
                    manager.cancel(card.tag, card.id)
                }
            }
        } catch (error: Exception) {
            Log.w(TAG, "核对遗留进度通知失败", error)
        }
    }
}
