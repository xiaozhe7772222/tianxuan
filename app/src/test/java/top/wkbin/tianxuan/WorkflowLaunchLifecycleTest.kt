// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan

import android.app.Application
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.koin.core.context.startKoin
import org.koin.core.context.stopKoin
import org.koin.dsl.module
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.android.controller.ActivityController
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.common.navigation.AppNavigationTarget.AgentSettings
import top.wkbin.tianxuan.core.common.navigation.AppNavigationTarget.WorkflowRun
import top.wkbin.tianxuan.core.common.navigation.GlobalNavigationBus
import top.wkbin.tianxuan.service.WorkflowForegroundService

/** Exercise the real Activity at CREATED only. No runtime, network or workflow is started. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, sdk = [29, 35])
class WorkflowLaunchLifecycleTest {
    private lateinit var bus: GlobalNavigationBus

    @Before fun start() {
        bus = GlobalNavigationBus()
        startKoin { modules(module { single { bus } }) }
    }

    @After fun stop() = stopKoin()

    private fun tap(id: String?) = Intent(WorkflowForegroundService.ACTION_OPEN_RUN).apply {
        id?.let { putExtra(WorkflowForegroundService.EXTRA_EXECUTION_ID, it) }
    }

    private fun launch(intent: Intent, state: Bundle? = null): ActivityController<MainActivity> =
        Robolectric.buildActivity(MainActivity::class.java, intent).create(state)

    private fun consume(id: String?) {
        val target = WorkflowRun(id)
        assertEquals(listOf(target), bus.events.replayCache)
        bus.clearLatest(target)
        assertTrue(bus.events.replayCache.isEmpty())
    }

    private fun ActivityController<MainActivity>.saveAndClose(): Bundle = Bundle().also {
        saveInstanceState(it)
        destroy()
    }

    private fun resetBus() {
        stopKoin()
        start()
    }

    private fun noRoute() {
        assertTrue("unexpected route: ${bus.events.replayCache}", bus.events.replayCache.isEmpty())
    }

    @Test fun consumedRouteDoesNotReturnWhenActivityIsRecreated() {
        val c = launch(tap("old"))
        consume("old")
        val restored = launch(tap("old"), c.saveAndClose())
        try { noRoute() } finally { restored.destroy() }
    }

    @Test fun consumedRouteStaysConsumedOnAnEmptyProcessBusEvenWithoutAnExecutionId() {
        val c = launch(tap(null))
        consume(null)
        val state = c.saveAndClose()
        resetBus()
        val restored = launch(tap(null), state)
        try { noRoute() } finally { restored.destroy() }
    }

    @Test fun unconsumedRouteSurvivesRestorationOnAnEmptyProcessBus() {
        val state = launch(tap("pending")).saveAndClose()
        resetBus()
        val c = launch(tap("pending"), state)
        consume("pending")
        val restored = launch(tap("pending"), c.saveAndClose())
        try { noRoute() } finally { restored.destroy() }
    }

    @Test fun unconsumedTapInTheSameProcessIsStillAvailable() {
        val c = launch(tap("pending"))
        val restored = launch(tap("pending"), c.saveAndClose())
        try { consume("pending") } finally { restored.destroy() }
    }

    @Test fun newTapForSameAndDifferentRunRemainsRoutableAfterRestoration() {
        val initial = launch(tap("first"))
        consume("first")
        val c = launch(tap("first"), initial.saveAndClose())
        try {
            noRoute()
            c.newIntent(tap("first"))
            consume("first")
            c.newIntent(tap("second"))
            consume("second")
            assertEquals("second", c.get().intent.getStringExtra(WorkflowForegroundService.EXTRA_EXECUTION_ID))
        } finally { c.destroy() }
    }

    @Test fun newLaunchWithDifferentIdIsNotDiscardedJustBecauseStateExists() {
        val initial = launch(tap("first"))
        consume("first")
        val state = initial.saveAndClose()
        resetBus()
        val c = launch(tap("second"), state)
        try { consume("second") } finally { c.destroy() }
    }

    @Test fun firstLaunchAndLastTapStayConsumedIfSystemRestoresOriginalIntent() {
        val c = launch(tap("first"))
        consume("first")
        c.newIntent(tap("second"))
        consume("second")
        val state = c.saveAndClose()
        resetBus()
        val restored = launch(tap("first"), state)
        try { noRoute() } finally { restored.destroy() }
    }

    @Test fun lastPendingTapSurvivesAnOriginalIntentBeingRestored() {
        val c = launch(tap("first"))
        consume("first")
        c.newIntent(tap("second"))
        val state = c.saveAndClose()
        resetBus()
        val restored = launch(tap("first"), state)
        try { consume("second") } finally { restored.destroy() }
    }

    @Test fun historyAloneDoesNotReplayButDirectTapDoes() {
        val c = launch(tap("history").addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY))
        try {
            noRoute()
            c.newIntent(tap("history"))
            consume("history")
        } finally { c.destroy() }
    }

    @Test fun unrelatedViewKeepsItsDataAndDoesNotSynthesizeAWorkflow() {
        val data = Uri.parse("https://example.invalid/only-a-fixture")
        val c = launch(Intent(Intent.ACTION_VIEW, data))
        try {
            assertEquals(data, c.get().intent.data)
            noRoute()
            c.newIntent(tap("fresh"))
            consume("fresh")
        } finally { c.destroy() }
    }

    @Test fun pendingNewIntentIsRestoredEvenWhenActivityOriginallyOpenedFromLauncher() {
        val c = launch(Intent(Intent.ACTION_MAIN))
        c.newIntent(tap("received"))
        val state = c.saveAndClose()
        resetBus()
        val restored = launch(Intent(Intent.ACTION_MAIN), state)
        try { consume("received") } finally { restored.destroy() }
    }

    @Test fun restorationCannotOverwriteANewerTargetInTheLiveBus() {
        val state = launch(tap("waiting")).saveAndClose()
        bus.navigateTo(AgentSettings)
        val restored = launch(tap("waiting"), state)
        try {
            assertEquals(listOf(AgentSettings), bus.events.replayCache)
        } finally { restored.destroy() }
    }

    @Test fun unrelatedLinkWithSavedStateIsNotTreatedAsARestoreRequest() {
        val state = launch(tap("waiting")).saveAndClose()
        resetBus()
        val data = Uri.parse("https://example.invalid/only-a-fixture")
        val c = launch(Intent(Intent.ACTION_VIEW, data), state)
        try {
            assertEquals(data, c.get().intent.data)
            noRoute()
        } finally { c.destroy() }
    }

    @Test fun freshLaunchForSameIdWithoutRestoredStateIsStillATap() {
        val c = launch(tap("repeat"))
        consume("repeat")
        c.saveAndClose()
        val next = launch(tap("repeat"))
        try { consume("repeat") } finally { next.destroy() }
    }
}
