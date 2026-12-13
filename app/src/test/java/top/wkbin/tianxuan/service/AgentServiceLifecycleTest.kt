// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.service

import android.Manifest
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.model.SessionRunState
import top.wkbin.tianxuan.core.model.SessionRunState.COMPLETED
import top.wkbin.tianxuan.core.model.SessionRunState.IDLE
import top.wkbin.tianxuan.core.model.SessionRunState.RUNNING

/** Exercise service callbacks and system cards, never a real provider or tool. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, sdk = [35])
class AgentServiceLifecycleTest {
    private lateinit var service: AgentForegroundService
    private lateinit var manager: NotificationManager
    private val cards get() = manager.activeNotifications.toList()

    @Before fun open() {
        service = newService()
        manager = service.getSystemService(NotificationManager::class.java)
        manager.cancelAll()
    }

    @After fun close() {
        service.onDestroy()
        manager.cancelAll()
    }

    private fun newService() = Robolectric.buildService(AgentForegroundService::class.java).create().get()

    private fun publish(vararg states: Pair<String, SessionRunState>) {
        service.updateNotifications(states.toMap(), emptyMap(), emptyMap(), now = 1_000L)
    }

    @Test @Config(sdk = [29, 35])
    fun recreationRetiresOnlyOrphanedAgentProgressEvenWhenNoTaskResumes() {
        publish("main" to RUNNING, "other" to RUNNING, "done" to RUNNING)
        publish("main" to RUNNING, "other" to RUNNING, "done" to COMPLETED)
        val secondary = cards.single { it.tag == "tianxuan-agent:other" }
        manager.notify("unrelated", secondary.id, secondary.notification)
        manager.notify("tianxuan-agent:else", secondary.id + 7, secondary.notification)
        // Lose the service's in-memory map without a graceful onDestroy callback.
        val replacement = newService()
        try {
            assertEquals(setOf("tianxuan-agent:done", "unrelated", "tianxuan-agent:else"), cards.map { it.tag }.toSet())
            assertEquals(0, cards.single { it.tag == "tianxuan-agent:done" }.notification.flags and Notification.FLAG_ONGOING_EVENT)
        } finally {
            replacement.onDestroy()
        }
    }

    @Test fun dataSyncTimeoutDropsProgressAndStopsEvenBeforeOnDestroy() {
        publish("main" to RUNNING, "other" to RUNNING, "done" to RUNNING)
        publish("main" to RUNNING, "other" to RUNNING, "done" to COMPLETED)
        val primary = cards.single { it.tag == null }
        service.startForeground(primary.id, primary.notification)
        service.onTimeout(5, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        val host = shadowOf(service)
        assertTrue(host.isForegroundStopped)
        assertEquals(AgentNoticeDelivery.Problem.TIMED_OUT, AgentNoticeDelivery.problem.value)
        assertTrue(host.isStoppedBySelf)
        service.refreshNotifications(mapOf("main" to RUNNING, "other" to RUNNING))
        assertEquals(listOf("tianxuan-agent:done"), cards.map { it.tag })
    }

    @Test @Config(sdk = [29, 35])
    fun stopBelongsToOneVisibleRunNotLaterRunsOfTheSameSession() {
        publish("main" to RUNNING, "second" to RUNNING)
        val stop = cards.single { it.tag != null }.notification.actions.single().actionIntent
        publish("main" to RUNNING, "second" to IDLE)
        publish("main" to RUNNING, "second" to RUNNING)
        val nextStop = cards.single { it.tag != null }.notification.actions.single().actionIntent
        assertNotEquals(stop, nextStop)
        assertFalse(service.ownsStop(shadowOf(stop).savedIntent))
        assertTrue(service.ownsStop(shadowOf(nextStop).savedIntent))
        assertFalse(service.ownsStop(Intent(shadowOf(nextStop).savedIntent)
            .putExtra(AgentForegroundService.EXTRA_SESSION_ID, "main")))
        publish("main" to IDLE, "second" to RUNNING)
        assertEquals(nextStop, cards.single().notification.actions.single().actionIntent)
    }

    @Test fun failedPromotionMustExitBeforeTakingAnyLeaseOrConstructingAnAgent() {
        shadowOf(service.application).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        val host = shadowOf(service)
        host.setThrowInStartForeground(SecurityException("foreground denied"))
        val result = service.onStartCommand(Intent(AgentForegroundService.ACTION_START), 0, 2)
        assertEquals(Service.START_NOT_STICKY, result)
        assertTrue(host.isStoppedBySelf)
        assertTrue(cards.isEmpty())
        assertEquals(AgentNoticeDelivery.Problem.FAILED, AgentNoticeDelivery.problem.value)
    }

    @Test @Config(sdk = [29, 35])
    fun appWideNotificationOptOutAlsoGatesStartsBelowAndroid13() {
        shadowOf(service.application).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        shadowOf(manager).setNotificationsEnabled(false)
        AgentForegroundService.start(service, "local")
        assertNull(shadowOf(service.application).nextStartedService)
        assertEquals(AgentNoticeDelivery.Problem.DISABLED, AgentNoticeDelivery.problem.value)
    }

    @Test fun declineAtRuntimeDoesNotStartAServiceAndGrantAllowsANewRequest() {
        val app = shadowOf(service.application)
        app.denyPermissions(Manifest.permission.POST_NOTIFICATIONS)
        AgentForegroundService.start(service, "local")
        assertNull(app.nextStartedService)
        assertEquals(AgentNoticeDelivery.Problem.DISABLED, AgentNoticeDelivery.problem.value)
        app.grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        AgentForegroundService.start(service, "local")
        val requested = app.nextStartedService
        assertEquals(AgentForegroundService.ACTION_START, requested.action)
        assertEquals("local", requested.getStringExtra(AgentForegroundService.EXTRA_SESSION_ID))
        assertNull(app.nextStartedService)
    }
}
