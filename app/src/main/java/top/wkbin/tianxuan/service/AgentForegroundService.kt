package top.wkbin.tianxuan.service

import org.koin.android.ext.android.inject
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.IBinder
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.RemoteInput
import top.wkbin.tianxuan.R
import top.wkbin.tianxuan.service.AgentNoticeDelivery.CHANNEL_ID
import top.wkbin.tianxuan.service.AgentNoticeDelivery.PRIMARY_NOTIFICATION_ID
import top.wkbin.tianxuan.service.AgentNoticeDelivery.SESSION_NOTIFICATION_ID
import top.wkbin.tianxuan.service.AgentNoticeDelivery.Problem
import top.wkbin.tianxuan.service.AgentNoticeDelivery.sessionTag
import top.wkbin.tianxuan.core.database.HarnessSessionRepository
import top.wkbin.tianxuan.core.model.SessionRunState
import top.wkbin.tianxuan.harness.HarnessLoop
import top.wkbin.tianxuan.lifecycle.ProcessingPowerLease
import top.wkbin.tianxuan.lifecycle.RuntimeLifecycleSupervisor
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlin.time.Duration.Companion.milliseconds

/**
 * Agent 后台执行前台服务：
 * 当任意一个或多个 Agent 正在运行时启动保活服务。
 * 为每个并行运行的 Agent 会话分发专属的系统通知（标题含会话名与当前执行动作），
 * 支持独立点击【停止】以及执行完毕后的【回复】续跑。
 */
class AgentForegroundService : Service() {

    val harnessLoop: HarnessLoop by inject()
    val sessionDao: HarnessSessionRepository by inject()
    val lifeCycleSupervisor: RuntimeLifecycleSupervisor by inject()

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var collecting = false
    /** 当前向 RuntimeLifecycleSupervisor 持有的保活租约（任意会话运行时持有）。 */
    private var powerLease: ProcessingPowerLease? = null
    private data class Display(val started: Long, val title: String, val status: String, val stopId: String)

    // Main dispatcher only. The first running session owns the untagged foreground slot.
    private val displays = linkedMapOf<String, Display>()
    private var notificationRefreshJob: Job? = null

    override fun onCreate() {
        super.onCreate()
        AgentNoticeDelivery.clearOrphanedProgress(this)
        runCatching {
            val manager = getSystemService(NotificationManager::class.java)
            val channel = NotificationChannel(
                CHANNEL_ID,
                getString(R.string.tianxuan_agent_notification_channel),
                NotificationManager.IMPORTANCE_HIGH,
            ).apply {
                description = "用于展示 AI 深度思考与任务进度的常驻通知"
                enableVibration(false)
                setSound(null, null)
                setShowBadge(true)
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            }
            manager.createNotificationChannel(channel)
            // 清理历史版本遗留的灵动岛/胶囊渠道，避免系统设置里残留无效项
            runCatching { manager.deleteNotificationChannel(LEGACY_CAPSULE_CHANNEL_ID) }
        }.onFailure { Log.w(TAG, "创建通知渠道失败", it) }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val targetSessionId = intent?.getStringExtra(EXTRA_SESSION_ID)
        when (intent?.action) {
            ACTION_STOP -> {
                runCatching {
                    if (!targetSessionId.isNullOrBlank() && ownsStop(intent) &&
                        harnessLoop.sessionRunStates.value[targetSessionId] == SessionRunState.RUNNING
                    ) harnessLoop.cancel(targetSessionId)
                }.onFailure { Log.w(TAG, "取消 Agent 失败", it) }
                if (!collecting) stopSelfResult(startId)
                return START_NOT_STICKY
            }
            else -> {
                if (!collecting) {
                    if (!AgentNoticeDelivery.canStart(this) || !promote()) {
                        stopSelf()
                        return START_NOT_STICKY
                    }
                    acquireLease()
                    collecting = true
                    serviceScope.launch {
                        combine(
                            harnessLoop.sessionRunStates,
                            harnessLoop.sessionStatuses,
                        ) { runStates, statuses ->
                            runStates to statuses
                        }.collectLatest { (runStates, statuses) ->
                            // Complete all asynchronous work before mutating the display set. If this
                            // collector is superseded, no half-applied removal can escape.
                            val titles = runStates.filterValues { it == SessionRunState.RUNNING }.keys.associateWith { id ->
                                try {
                                    sessionDao.findById(id)?.title
                                } catch (cancelled: CancellationException) {
                                    throw cancelled
                                } catch (_: Exception) {
                                    null
                                } ?: displays[id]?.title ?: getString(R.string.tianxuan_agent_default_title)
                            }
                            currentCoroutineContext().ensureActive()
                            if (runStates != harnessLoop.sessionRunStates.value) return@collectLatest
                            if (updateNotifications(runStates, statuses, titles)) {
                                acquireLease()
                                startNotificationRefresh()
                            } else {
                                stopNotificationRefresh()
                                releaseLease()
                                stopForegroundSafely(STOP_FOREGROUND_REMOVE)
                                stopSelf()
                            }
                        }
                    }
                }
                return START_STICKY
            }
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    internal fun ownsStop(intent: Intent): Boolean {
        val owner = displays[intent.getStringExtra(EXTRA_SESSION_ID)] ?: return false
        return intent.action == ACTION_STOP && intent.identifier == owner.stopId
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        // Android 15 dataSync timeout: stop the service, not the underlying user task.
        AgentNoticeDelivery.report(Problem.TIMED_OUT)
        stopForegroundSafely(STOP_FOREGROUND_REMOVE)
        stopSelf()
        disposeProgress()
    }

    override fun onDestroy() {
        disposeProgress()
        super.onDestroy()
    }

    private fun disposeProgress() {
        stopNotificationRefresh()
        displays.keys.forEach(::clearTagged)
        displays.clear()
        releaseLease()
        serviceScope.cancel()
    }

    /** Remove an ended session immediately, without stopping another session's foreground slot. */
    internal fun updateNotifications(
        states: Map<String, SessionRunState>,
        statuses: Map<String, String>,
        titles: Map<String, String>,
        now: Long = SystemClock.elapsedRealtime(),
    ): Boolean {
        val previousPrimary = displays.keys.firstOrNull()
        val retired = displays.filterKeys { states[it] != SessionRunState.RUNNING }
        displays.keys.removeAll(retired.keys)
        states.forEach { (id, state) ->
            if (state != SessionRunState.RUNNING || id.isBlank()) return@forEach
            displays[id] = Display(
                displays[id]?.started ?: now,
                titles[id] ?: getString(R.string.tianxuan_agent_default_title),
                statuses[id]?.takeIf(String::isNotBlank) ?: getString(R.string.tianxuan_agent_thinking),
                displays[id]?.stopId ?: java.util.UUID.randomUUID().toString(),
            )
        }
        // A promoted session already had a secondary slot. Remove only the tagged copy.
        displays.keys.firstOrNull()?.takeIf { it != previousPrimary }?.let(::clearTagged)
        refreshNotifications(states, now)
        retired.forEach { (id, display) ->
            if (states[id] == SessionRunState.COMPLETED) {
                safeNotify(sessionTag(id), completedNotification(id, display.title))
            } else {
                // Waiting, cancelled, failed or deleted is not a successful completion.
                clearTagged(id)
            }
        }
        return displays.isNotEmpty()
    }

    internal fun refreshNotifications(states: Map<String, SessionRunState>, now: Long = SystemClock.elapsedRealtime()) {
        val primary = displays.keys.firstOrNull()
        displays.forEach { (id, display) ->
            if (states[id] != SessionRunState.RUNNING) return@forEach
            val elapsed = (now - display.started).coerceAtLeast(0L) / 1_000L
            val tag = if (id == primary) null else sessionTag(id)
            safeNotify(tag, sessionNotification(id, display, elapsed))
        }
    }

    private fun startNotificationRefresh() {
        if (notificationRefreshJob?.isActive == true) return
        notificationRefreshJob = serviceScope.launch {
            while (isActive) {
                delay(NOTIFICATION_REFRESH_INTERVAL_MS.milliseconds)
                refreshNotifications(harnessLoop.sessionRunStates.value)
            }
        }
    }

    private fun stopNotificationRefresh() {
        notificationRefreshJob?.cancel()
        notificationRefreshJob = null
    }

    /** 向 [RuntimeLifecycleSupervisor] 申请租约（幂等，已持有时跳过）。 */
    private fun acquireLease() {
        if (powerLease != null) return
        powerLease = lifeCycleSupervisor.acquireLease(LEASE_HOLDER_ID)
        Log.i(TAG, "Acquired power lease from RuntimeLifecycleSupervisor")
    }

    /** 释放租约；幂等，安全多次调用。 */
    private fun releaseLease() {
        powerLease?.close()
        powerLease = null
        Log.i(TAG, "Released power lease from RuntimeLifecycleSupervisor")
    }

    private fun clearTagged(sessionId: String) {
        runCatching { getSystemService(NotificationManager::class.java).cancel(sessionTag(sessionId), SESSION_NOTIFICATION_ID) }
            .onFailure { Log.w(TAG, "清理会话通知失败", it) }
    }

    private fun placeholderNotification(status: String) = runningNotification(
        title = getString(R.string.tianxuan_agent_default_title),
        contentText = status,
        stopPendingIntent = null,
    )

    private fun sessionNotification(
        sessionId: String,
        display: Display,
        elapsedSeconds: Long,
    ): Notification {
        val stopPending = PendingIntent.getService(
            this,
            SESSION_NOTIFICATION_ID,
            Intent(this, AgentForegroundService::class.java)
                .setAction(ACTION_STOP)
                .setIdentifier(display.stopId)
                .putExtra(EXTRA_SESSION_ID, sessionId),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        val status = display.status
        val contentText = if (elapsedSeconds > 0) {
            "${formatElapsed(elapsedSeconds)} · $status"
        } else {
            status
        }
        return runningNotification(
            title = "天玄 · ${display.title}",
            contentText = contentText,
            stopPendingIntent = stopPending,
        )
    }

    private fun runningNotification(
        title: String,
        contentText: String,
        stopPendingIntent: PendingIntent?,
    ): Notification = NotificationCompat.Builder(this, CHANNEL_ID)
        .setSmallIcon(R.drawable.tianxuan_notification)
        .setContentTitle(title)
        .setContentText(contentText)
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .setAutoCancel(false)
        .setCategory(NotificationCompat.CATEGORY_PROGRESS)
        .setPriority(NotificationCompat.PRIORITY_MAX)
        .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
        .setProgress(0, 0, true)
        .apply {
            if (stopPendingIntent != null) addAction(
                R.drawable.tianxuan_notification, getString(R.string.tianxuan_notification_stop), stopPendingIntent,
            )
        }
        .build()

    private fun completedNotification(sessionId: String, title: String): Notification {
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        val replyPending = PendingIntent.getBroadcast(
            this,
            SESSION_NOTIFICATION_ID,
            Intent(this, AgentReplyReceiver::class.java)
                .setIdentifier(sessionTag(sessionId))
                .putExtra(EXTRA_SESSION_ID, sessionId),
            flags,
        )
        val remoteInput = RemoteInput.Builder(KEY_REPLY).setLabel(getString(R.string.tianxuan_notification_reply_to, title)).build()
        val replyAction = NotificationCompat.Action.Builder(
            R.drawable.tianxuan_notification,
            getString(R.string.tianxuan_notification_reply),
            replyPending,
        ).addRemoteInput(remoteInput).build()

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.tianxuan_notification)
            .setContentTitle(getString(R.string.tianxuan_agent_task_completed, title))
            .setContentText(getString(R.string.tianxuan_agent_next_task_hint))
            .setStyle(
                NotificationCompat.BigTextStyle()
                    .bigText(getString(R.string.tianxuan_agent_next_task_hint)),
            )
            .setAutoCancel(true)
            .setOngoing(false)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .addAction(replyAction)
            .build()
    }

    private fun formatElapsed(seconds: Long): String = when {
        seconds < 60 -> "${seconds}秒"
        seconds < 3600 -> "${seconds / 60}分${seconds % 60}秒"
        else -> "${seconds / 3600}小时${(seconds % 3600) / 60}分"
    }

    private fun promote(): Boolean = try {
        startForeground(PRIMARY_NOTIFICATION_ID, placeholderNotification(getString(R.string.tianxuan_agent_ready)))
        AgentNoticeDelivery.report(null)
        true
    } catch (error: Exception) {
        AgentNoticeDelivery.report(Problem.FAILED)
        Log.w(TAG, "startForeground 失败", error)
        false
    }

    private fun stopForegroundSafely(flag: Int) {
        runCatching { stopForeground(flag) }
            .onFailure { Log.w(TAG, "stopForeground 失败", it) }
    }

    private fun safeNotify(tag: String?, notification: Notification) {
        runCatching {
            val id = if (tag == null) PRIMARY_NOTIFICATION_ID else SESSION_NOTIFICATION_ID
            getSystemService(NotificationManager::class.java).notify(tag, id, notification)
        }.onFailure { Log.w(TAG, "发布通知失败", it) }
    }

    companion object {
        const val ACTION_START = "top.wkbin.tianxuan.action.AGENT_START"
        const val ACTION_STOP = "top.wkbin.tianxuan.action.AGENT_STOP"
        const val EXTRA_SESSION_ID = "extra_session_id"
        const val KEY_REPLY = "agent_reply"
        private const val LEGACY_CAPSULE_CHANNEL_ID = "tianxuan-agent-capsule-v4"
        private const val TAG = "AgentForegroundService"
        private const val LEASE_HOLDER_ID = "agent"
        /** 运行期间通知刷新间隔：2 秒，平滑更新状态与运行时长。 */
        private const val NOTIFICATION_REFRESH_INTERVAL_MS = 2_000L

        fun start(context: Context, sessionId: String? = null) {
            if (!AgentNoticeDelivery.canStart(context)) return
            val intent = Intent(context, AgentForegroundService::class.java)
                .setAction(ACTION_START)
            sessionId?.let { intent.putExtra(EXTRA_SESSION_ID, it) }
            runCatching { context.startForegroundService(intent) }
                .onFailure {
                    AgentNoticeDelivery.report(Problem.FAILED)
                    Log.w(TAG, "启动 Agent 前台服务失败", it)
                }
        }

        fun startFromReply(context: Context, sessionId: String? = null) {
            start(context, sessionId)
        }
    }
}
