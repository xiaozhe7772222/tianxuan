package top.wkbin.tianxuan.workflow

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import kotlin.math.absoluteValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import top.wkbin.tianxuan.harness.workflow.WorkflowRunManager

/**
 * 后台审批通知：App 在后台时出现待审批工作流节点，发 IMPORTANCE_HIGH 通知
 * （带 批准/拒绝 按钮），点正文打开运行页。回到前台（或审批已处理）后自动撤掉通知。
 */
class WorkflowApprovalNotifier(
    private val runManager: WorkflowRunManager,
    private val foregroundTracker: AppForegroundTracker,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    // 每个运行只有一张审批卡。只记录平台已接受的节点，手动划掉不因其他运行更新而重发。
    private val notifiedNodes = mutableMapOf<String, String>()
    private var started = false

    fun start(context: Context) {
        if (started) return
        started = true
        val appContext = context.applicationContext
        scope.launch {
            combine(runManager.pendingApprovals, foregroundTracker.inForeground) { approvals, foreground ->
                approvals to foreground
            }.collect { (approvals, foreground) ->
                if (foreground) {
                    // 前台与审批结束可能合并在同一个快照里，也要撤回已不在待批列表中的旧卡。
                    (notifiedNodes.keys + approvals.keys).forEach { revoke(appContext, it) }
                    notifiedNodes.clear()
                    return@collect
                }
                (notifiedNodes.keys - approvals.keys).forEach { executionId ->
                    notifiedNodes.remove(executionId)
                    revoke(appContext, executionId)
                }
                approvals.forEach { (executionId, request) ->
                    val previous = notifiedNodes[executionId]
                    if (previous == request.nodeId) return@forEach
                    if (notifyApproval(appContext, executionId, request.nodeId, request.title)) {
                        notifiedNodes[executionId] = request.nodeId
                    } else if (previous != null) {
                        // 新节点发布失败时不保留旧节点的操作。仅在后续快照到来时再尝试。
                        notifiedNodes.remove(executionId)
                        revoke(appContext, executionId)
                    }
                }
            }
        }
    }

    private fun notifyApproval(context: Context, executionId: String, nodeId: String, title: String): Boolean {
        return runCatching {
            if (!hasNotificationPermission(context)) return false
            val manager = context.getSystemService(NotificationManager::class.java)
            if (!manager.areNotificationsEnabled()) return false
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, "工作流审批", NotificationManager.IMPORTANCE_HIGH).apply {
                    description = "工作流执行到人工审批节点时的提醒"
                    lockscreenVisibility = Notification.VISIBILITY_PUBLIC
                },
            )
            val approvePending = PendingIntent.getBroadcast(
                context,
                decisionRequestCode(executionId, nodeId, approve = true),
                Intent(context, WorkflowApprovalReceiver::class.java)
                    .setAction(WorkflowApprovalReceiver.ACTION_DECIDE)
                    .putExtra(WorkflowApprovalReceiver.EXTRA_EXECUTION_ID, executionId)
                    .putExtra(WorkflowApprovalReceiver.EXTRA_NODE_ID, nodeId)
                    .putExtra(WorkflowApprovalReceiver.EXTRA_APPROVED, true),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val denyPending = PendingIntent.getBroadcast(
                context,
                decisionRequestCode(executionId, nodeId, approve = false),
                Intent(context, WorkflowApprovalReceiver::class.java)
                    .setAction(WorkflowApprovalReceiver.ACTION_DECIDE)
                    .putExtra(WorkflowApprovalReceiver.EXTRA_EXECUTION_ID, executionId)
                    .putExtra(WorkflowApprovalReceiver.EXTRA_NODE_ID, nodeId)
                    .putExtra(WorkflowApprovalReceiver.EXTRA_APPROVED, false),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val openRun = PendingIntent.getActivity(
                context,
                executionId.hashCode().absoluteValue,
                Intent(context, top.wkbin.tianxuan.MainActivity::class.java)
                    .setAction(top.wkbin.tianxuan.service.WorkflowForegroundService.ACTION_OPEN_RUN)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                    .putExtra(top.wkbin.tianxuan.service.WorkflowForegroundService.EXTRA_EXECUTION_ID, executionId),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val notification = NotificationCompat.Builder(context, CHANNEL_ID)
                .setSmallIcon(top.wkbin.tianxuan.R.drawable.tianxuan_notification)
                .setContentTitle("工作流等待审批")
                .setContentText(title.ifBlank { "节点 $nodeId 需要你批准后继续执行" })
                .setStyle(
                    NotificationCompat.BigTextStyle()
                        .bigText(title.ifBlank { "节点 $nodeId 需要你批准后继续执行" }),
                )
                .setContentIntent(openRun)
                .setAutoCancel(true)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setCategory(NotificationCompat.CATEGORY_REMINDER)
                .addAction(NotificationCompat.Action(top.wkbin.tianxuan.R.drawable.tianxuan_notification, "批准", approvePending))
                .addAction(NotificationCompat.Action(top.wkbin.tianxuan.R.drawable.tianxuan_notification, "拒绝", denyPending))
                .build()
            manager.notify(notificationId(executionId), notification)
        }.onFailure { Log.w(TAG, "发布审批通知失败", it) }.isSuccess
    }

    private fun revoke(context: Context, executionId: String) {
        runCatching {
            context.getSystemService(NotificationManager::class.java).cancel(notificationId(executionId))
        }
    }

    private fun hasNotificationPermission(context: Context): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED

    private fun notificationId(executionId: String): Int =
        NOTIFICATION_ID_BASE + (executionId.hashCode().absoluteValue % 9000)

    private fun decisionRequestCode(executionId: String, nodeId: String, approve: Boolean): Int =
        (if (approve) 1 else 2) * 10_000_000 +
            (executionId.hashCode().absoluteValue % 5_000_000) +
            (nodeId.hashCode().absoluteValue % 1_000_000)

    private companion object {
        const val CHANNEL_ID = "tianxuan-workflow-approval"
        const val NOTIFICATION_ID_BASE = 13_001
        const val TAG = "WorkflowApprovalNotif"
    }
}
