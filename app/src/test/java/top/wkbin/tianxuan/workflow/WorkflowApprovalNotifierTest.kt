// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.workflow

import android.Manifest
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.os.Looper
import java.lang.reflect.Proxy
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.Json
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowNotificationManager
import top.wkbin.tianxuan.core.database.WorkflowRepository
import top.wkbin.tianxuan.core.model.workflow.WorkflowApprovalRequest
import top.wkbin.tianxuan.harness.workflow.WorkflowApprovalBroker
import top.wkbin.tianxuan.harness.workflow.WorkflowRunManager
import top.wkbin.tianxuan.harness.workflow.WorkflowScheduler
import top.wkbin.tianxuan.runtime.LinuxRuntime

/** Simulate failed system delivery. No action is ever clicked and no workflow is started. */
@Implements(NotificationManager::class)
class ApprovalNotificationShadow : ShadowNotificationManager() {
    var failNext = false
    var attempts = 0

    @Implementation
    override fun notify(id: Int, notification: Notification) {
        attempts++
        if (failNext) {
            failNext = false
            throw SecurityException("synthetic delivery failure")
        }
        super.notify(id, notification)
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, sdk = [29, 35], shadows = [ApprovalNotificationShadow::class])
class WorkflowApprovalNotifierTest {
    private lateinit var app: Application
    private lateinit var manager: NotificationManager
    private lateinit var system: ApprovalNotificationShadow
    private lateinit var notifier: WorkflowApprovalNotifier
    private lateinit var pending: MutableStateFlow<Map<String, WorkflowApprovalRequest>>
    private lateinit var foreground: MutableStateFlow<Boolean>

    private val first = WorkflowApprovalRequest("execution-one", "node-a", "A", "")
    private val second = WorkflowApprovalRequest("execution-two", "node-b", "B", "")
    private val shown get() = manager.activeNotifications.map { it.notification.extras.getString(Notification.EXTRA_TEXT) }.toSet()

    private inline fun <reified T> unused(): T =
        Proxy.newProxyInstance(T::class.java.classLoader, arrayOf(T::class.java)) { _, method, _ ->
            error("Unexpected operation: " + method.name)
        } as T

    @Suppress("UNCHECKED_CAST")
    private fun <T> field(owner: Any, name: String) =
        owner.javaClass.getDeclaredField(name).apply { isAccessible = true }.get(owner) as T

    @Before fun open() {
        app = RuntimeEnvironment.getApplication()
        manager = app.getSystemService(NotificationManager::class.java)
        system = Shadow.extract(manager)
        manager.cancelAll()
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        val tracker = AppForegroundTracker()
        val runs = WorkflowRunManager(
            WorkflowScheduler(emptySet(), WorkflowApprovalBroker()),
            unused<WorkflowRepository>(), unused<LinuxRuntime>(), Json,
        )
        pending = field(runs, "_pendingApprovals")
        foreground = field(tracker, "_inForeground")
        notifier = WorkflowApprovalNotifier(runs, tracker)
        notifier.start(app)
        idle()
    }

    @After fun close() {
        if (::notifier.isInitialized) field<CoroutineScope>(notifier, "scope").cancel()
        if (::manager.isInitialized) manager.cancelAll()
        idle()
    }

    private fun idle() = shadowOf(Looper.getMainLooper()).idle()

    private fun deliver(vararg requests: WorkflowApprovalRequest) {
        pending.value = requests.associateBy { it.executionId }
        idle()
    }

    @Test @Config(sdk = [35])
    fun permissionDenialDoesNotSuppressAnApprovalAfterGrantAndNewSnapshot() {
        shadowOf(app).denyPermissions(Manifest.permission.POST_NOTIFICATIONS)
        deliver(first)
        assertTrue(shown.isEmpty())
        assertEquals(0, system.attempts)
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        idle()
        assertTrue(shown.isEmpty())
        deliver(first, second)
        assertEquals(setOf("A", "B"), shown)
    }

    @Test fun appWideOptOutDoesNotCountAsDeliveryOnEitherApi() {
        system.setNotificationsEnabled(false)
        deliver(first)
        assertEquals(0, system.attempts)
        assertTrue(shown.isEmpty())
        system.setNotificationsEnabled(true)
        idle()
        assertTrue(shown.isEmpty())
        deliver(first, second)
        assertEquals(setOf("A", "B"), shown)
    }

    @Test fun failedPostIsRetriedOnlyOnLaterSnapshot() {
        system.failNext = true
        deliver(first)
        assertEquals(1, system.attempts)
        assertTrue(shown.isEmpty())
        deliver(first, second)
        assertEquals(setOf("A", "B"), shown)
        assertEquals(3, system.attempts)
    }

    @Test fun foregroundAndResolvedApprovalInOneMainTurnRetireItsCard() {
        deliver(first)
        assertEquals(setOf("A"), shown)
        foreground.value = true
        pending.value = emptyMap()
        idle()
        assertTrue(shown.isEmpty())
        foreground.value = false
        idle()
        assertTrue(shown.isEmpty())
    }

    @Test fun manualDismissalIsNotUndoneByAnUnrelatedSnapshot() {
        deliver(first)
        manager.cancel(manager.activeNotifications.single().id)
        deliver(first, second)
        assertEquals(setOf("B"), shown)
        assertEquals(2, system.attempts)
    }

    @Test fun foregroundHidesPendingCardsAndBackgroundRestoresOnlyCurrentOnes() {
        deliver(first, second)
        assertEquals(setOf("A", "B"), shown)
        foreground.value = true
        idle()
        assertTrue(shown.isEmpty())
        deliver(second)
        assertTrue(shown.isEmpty())
        foreground.value = false
        idle()
        assertEquals(setOf("B"), shown)
        deliver()
        assertTrue(shown.isEmpty())
    }

    @Test fun replacingANodeRetiresItsMarkerSoTheFirstNodeCanReturn() {
        deliver(first)
        val other = first.copy(nodeId = "node-c", title = "C")
        deliver(other)
        assertEquals(setOf("C"), shown)
        deliver(first)
        assertEquals(setOf("A"), shown)
    }

    @Test fun failedNodeReplacementDoesNotLeaveAnObsoleteDecisionCard() {
        deliver(first)
        system.failNext = true
        val other = first.copy(nodeId = "node-c", title = "C")
        deliver(other)
        assertTrue(shown.isEmpty())
        deliver(other, second)
        assertEquals(setOf("C", "B"), shown)
    }
}
