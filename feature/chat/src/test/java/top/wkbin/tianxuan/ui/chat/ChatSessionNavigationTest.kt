package top.wkbin.tianxuan.ui.chat

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.After
import org.junit.Assert.*
import org.junit.Test

class ChatSessionNavigationTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val ids = MutableStateFlow("")
    private var errors = 0
    private val navigation = ChatSessionNavigation(scope, ids) { errors++ }
    private val ready = CompletableDeferred<Unit>()
    private val loaded = mutableListOf<String?>()

    @After fun close() { scope.cancel() }

    @Test fun selectionWinsBeforeRestoreLookupCompletes() {
        navigation.restore({ ready.await(); "stale" }) { loaded.add(it) }
        navigation.select { loaded += "chosen" }
        assertTrue(navigation.busy.value)
        ready.complete(Unit)
        assertEquals(listOf("chosen"), loaded)
        assertFalse(navigation.busy.value)
    }

    @Test fun deletingOtherSessionDuringStartupDoesNotSuppressFirstRestore() {
        navigation.restore({ ready.await(); "active" }) { ids.value = it!!; loaded += it }
        navigation.mutate { loaded += "delete other" }
        ready.complete(Unit)
        assertEquals("active", ids.value)
        assertEquals(listOf("active", "delete other"), loaded)
        assertFalse(navigation.busy.value)
    }

    @Test fun selectionDuringLoadCannotInterleaveHalfCreatedSessions() {
        navigation.restore({ null }) { loaded += "create"; ready.await(); loaded += "saved" }
        navigation.select { loaded += "switch" }
        assertTrue(navigation.busy.value)
        assertEquals(listOf("create"), loaded)
        ready.complete(Unit)
        assertEquals(listOf("create", "saved", "switch"), loaded)
        assertFalse(navigation.busy.value)
    }

    @Test fun existingOrExternallySelectedSessionsAreNeverReplaced() {
        ids.value = "active"
        navigation.restore({ "stale" }) { loaded += it }
        ids.value = ""
        navigation.restore({ ready.await(); "stale" }) { loaded += it }
        ids.value = "external"
        ready.complete(Unit)
        assertTrue(loaded.isEmpty())
        assertFalse(navigation.busy.value)
    }

    @Test fun cancellationIsNotAnErrorAndReleasesAllBusyControls() {
        navigation.restore({ ready.await(); "stale" }) { loaded += it }
        navigation.select { loaded += "waiting" }
        scope.cancel()
        assertFalse(navigation.busy.value)
        assertEquals(0, errors)
        assertTrue(loaded.isEmpty())
    }

    @Test fun temporaryStorageFailureDoesNotLockComposer() {
        navigation.restore({ error("read failed") }) { loaded += it }
        assertEquals(1, errors)
        assertFalse(navigation.busy.value)
        navigation.select { loaded += "manual" }
        assertEquals(listOf("manual"), loaded)
    }
}
