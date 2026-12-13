// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.service

import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.service.notification.StatusBarNotification
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.model.SessionRunState
import top.wkbin.tianxuan.core.model.SessionRunState.*

/** Exercise the Android notification manager without starting a task or invoking any actions. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, sdk = [35])
class AgentNotificationTest {
    private lateinit var service: AgentForegroundService
    private lateinit var manager: NotificationManager
    private val cards get() = manager.activeNotifications.toList()
    private val StatusBarNotification.target get() =
        shadowOf(notification.actions.single().actionIntent).savedIntent.getStringExtra(AgentForegroundService.EXTRA_SESSION_ID)
    private val StatusBarNotification.ongoing get() = notification.flags and Notification.FLAG_ONGOING_EVENT != 0

    @Before fun open() {
        service = Robolectric.buildService(AgentForegroundService::class.java).create().get()
        manager = service.getSystemService(NotificationManager::class.java)
        manager.cancelAll()
    }

    @After fun close() {
        service.onDestroy()
        manager.cancelAll()
    }

    private fun publish(vararg state: Pair<String, SessionRunState>, now: Long = 1_000L): Boolean {
        val states = state.toMap()
        return service.updateNotifications(states, emptyMap(), states.keys.associateWith { "Task $it" }, now)
    }

    @Test fun finishingThePrimaryPromotesTheOtherSessionWithoutRestartingItsClock() {
        assertTrue(publish("A" to RUNNING, "B" to RUNNING))
        val primary = cards.single { it.tag == null }
        assertEquals("A", primary.target)
        assertTrue(publish("A" to COMPLETED, "B" to RUNNING, now = 6_000L))
        assertEquals(2, cards.size)
        val live = cards.single { it.tag == null }
        assertEquals(primary.id, live.id)
        assertEquals("B", live.target)
        assertTrue(live.ongoing)
        assertTrue(live.notification.extras.getCharSequence(Notification.EXTRA_TEXT)?.startsWith("5秒") == true)
        val done = cards.single { it.tag != null }
        assertEquals("A", done.target)
        assertFalse(done.ongoing)
        assertEquals("A", primary.target)
    }

    @Test fun nonCompletionStatesDoNotPublishSuccessAndOldRefreshCannotRestoreThem() {
        for (state in listOf(IDLE, WAITING_APPROVAL, FAILED, null)) {
            assertTrue(publish("A" to RUNNING, "B" to RUNNING))
            val states = mutableMapOf("B" to RUNNING)
            if (state != null) states["A"] = state
            assertTrue(service.updateNotifications(states, emptyMap(), emptyMap()))
            service.refreshNotifications(mapOf("A" to RUNNING, "B" to RUNNING))
            assertEquals("B", cards.single().target)
            assertTrue(cards.single().ongoing)
        }
    }

    @Test @Config(sdk = [29, 35])
    fun collidingSessionHashesNeverShareStopOrReplyActions() {
        assertEquals("FB".hashCode(), "Ea".hashCode())
        assertTrue(publish("P" to RUNNING, "FB" to RUNNING, "Ea" to RUNNING))
        val running = cards.filter { it.tag != null }
        assertEquals(setOf("FB", "Ea"), running.map { it.target }.toSet())
        assertNotEquals(running.first().notification.actions.first().actionIntent, running.last().notification.actions.first().actionIntent)
        assertFalse(publish("P" to COMPLETED, "FB" to COMPLETED, "Ea" to COMPLETED))
        // The untagged foreground slot belongs to the Service, which removes it on the false return.
        val completed = cards.filter { it.tag != null }
        assertEquals(3, completed.size)
        assertTrue(completed.none { it.ongoing })
        assertEquals(setOf("P", "FB", "Ea"), completed.map { it.target }.toSet())
    }

    @Test fun resumingAfterACompletedRoundDropsItsReplyCardButNotAnotherSessions() {
        publish("A" to RUNNING, "B" to RUNNING)
        assertFalse(publish("A" to COMPLETED, "B" to COMPLETED))
        assertTrue(publish("B" to RUNNING, "A" to COMPLETED))
        assertEquals(2, cards.size)
        assertEquals("B", cards.single { it.ongoing }.target)
        assertEquals("A", cards.single { !it.ongoing }.target)
    }

    @Test fun cancellingTheSecondaryNeverRemovesOrReplacesTheForegroundOwner() {
        publish("first" to RUNNING, "second" to RUNNING)
        val foreground = cards.single { it.tag == null }
        assertTrue(publish("second" to IDLE, "first" to RUNNING, now = 2_000L))
        assertEquals(foreground.id, cards.single().id)
        assertEquals("first", cards.single().target)
        assertEquals(foreground.notification.actions.first().actionIntent, cards.single().notification.actions.first().actionIntent)
        service.refreshNotifications(mapOf("first" to RUNNING, "second" to RUNNING))
        assertEquals("first", cards.single().target)
    }

    @Test fun reorderingStatesKeepsTheOriginalPrimaryAndOnlyTheSecondaryCompletes() {
        publish("A" to RUNNING, "B" to RUNNING)
        publish("B" to RUNNING, "A" to RUNNING)
        assertEquals("A", cards.single { it.tag == null }.target)
        assertTrue(publish("B" to COMPLETED, "A" to RUNNING))
        assertEquals("A", cards.single { it.ongoing }.target)
        assertEquals("B", cards.single { !it.ongoing }.target)
    }
}
