package top.wkbin.tianxuan.flutter

import android.os.Looper
import android.webkit.WebView
import android.widget.FrameLayout
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadows.ShadowWebView
import top.wkbin.tianxuan.core.browser.TianXuanNewTab
import top.wkbin.tianxuan.runtime.browser.BrowserEvent
import top.wkbin.tianxuan.runtime.browser.BrowserEventBus
import top.wkbin.tianxuan.runtime.browser.BrowserRegistryImpl
import top.wkbin.tianxuan.runtime.browser.cdp.DebugPausedState
import top.wkbin.tianxuan.runtime.browser.engine.AndroidInAppBrowserEngine
import top.wkbin.tianxuan.runtime.browser.engine.WebViewTabPool

/** Production engine + pool + PlatformView with shadowed Android WebView. No external loading. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, manifest = Config.NONE, shadows = [BrowserSurfaceTest.LoadedWebView::class])
class BrowserSurfaceTest {
    @Implements(WebView::class)
    class LoadedWebView : ShadowWebView() {
        @Implementation fun getProgress() = 100
    }

    private val context get() = RuntimeEnvironment.getApplication()
    private val bus = BrowserEventBus()
    private val registry = BrowserRegistryImpl(bus)
    private val pool by lazy { WebViewTabPool(context, bus) }
    private val engine by lazy { AndroidInAppBrowserEngine(context, bus, pool) }
    private val surface by lazy { BrowserSurface(context, 12) { _, _ -> } }

    private suspend fun send(name: String, key: Int, target: Int = 0): Map<String, Any?> =
        surface.act(BrowserCommand(name, 12, key, target), registry)

    @Test fun noEngineNoPrematureCreationAndCrossParentSafety() = runBlocking {
        assertEquals("unavailable", surface.render(registry)["status"])
        registry.registerEngine(engine)
        assertEquals("empty", surface.render(registry)["status"])
        assertTrue(engine.listTabs().isEmpty())
        engine.openTab(TianXuanNewTab.URL, true)
        val original = FrameLayout(context)
        val view = engine.activeWebView()!!
        original.addView(view)
        assertEquals("busy", surface.render(registry)["status"])
        surface.dispose()
        assertSame(original, view.parent)
        assertFalse(shadowOf(view).wasDestroyCalled())
    }

    @Test fun multipleTabsBorrowByIdentityNeverEmitInternalIDsAndDetachWithoutDestroying() = runBlocking {
        registry.registerEngine(engine)
        surface.render(registry)
        send("newTab", 0)
        val first = engine.activeWebView()!!
        val token = engine.activeTab()!!
        val firstEvent = surface.render(registry)
        assertSame(surface.getView(), first.parent)
        assertFalse(firstEvent.toString().contains(token.tabId))
        val firstKey = firstEvent["active"] as Int
        send("newTab", firstKey)
        val second = engine.activeWebView()!!
        bus.publish(BrowserEvent.PageChanged(token.tabId, "https://host.invalid/SECRET?secret=SECRET", "SECRET"))
        val event = surface.render(registry)
        assertFalse(event.toString().contains("SECRET"))
        assertEquals(2, (event["tabs"] as List<*>).size)
        assertNull(first.parent)
        assertSame(surface.getView(), second.parent)
        val secondKey = event["active"] as Int
        send("selectTab", secondKey, firstKey)
        assertEquals(firstKey, surface.render(registry)["active"])
        assertSame(surface.getView(), first.parent)
        assertNull(second.parent)
        surface.dispose()
        assertNull(first.parent)
        assertSame(first, engine.activeWebView())
        assertFalse(shadowOf(first).wasDestroyCalled())
        assertFalse(shadowOf(second).wasDestroyCalled())
        assertEquals(2, engine.listTabs().size)
    }

    @Test fun oldControlsCannotCloseNewTabOrActAcrossReattachment() = runBlocking {
        registry.registerEngine(engine)
        surface.render(registry)
        send("newTab", 0)
        val key = surface.render(registry)["active"] as Int
        engine.openTab(TianXuanNewTab.URL, true)
        assertTrue(runCatching { send("closeTab", key) }.exceptionOrNull() is BrowserRejected)
        val next = surface.render(registry)["active"] as Int
        assertTrue(runCatching { surface.act(BrowserCommand("closeTab", 13, next), registry) }
            .exceptionOrNull() is BrowserRejected)
        surface.release()
        surface.render(registry)
        assertTrue(runCatching { send("closeTab", next) }.exceptionOrNull() is BrowserRejected)
        assertEquals(2, engine.listTabs().size)
    }

    @Test fun closeDelegatesToEngineOnlyForActiveTab() = runBlocking {
        registry.registerEngine(engine)
        surface.render(registry)
        send("newTab", 0)
        val key = surface.render(registry)["active"] as Int
        val view = engine.activeWebView()!!
        coroutineScope {
            val result = async(start = CoroutineStart.UNDISPATCHED) { send("closeTab", key) }
            // closeTab suspends for IO before posting destruction to the Android main looper.
            // Yield to the coroutine and pump the paused looper before the engine timeout.
            withTimeout(1_500L) {
                while (!result.isCompleted) {
                    yield()
                    shadowOf(Looper.getMainLooper()).idle()
                }
            }
            assertEquals(true, result.await()["accepted"])
        }
        assertTrue(engine.listTabs().isEmpty())
        assertTrue(shadowOf(view).wasDestroyCalled())
        assertEquals("empty", surface.render(registry)["status"])
    }

    @Test fun passivePauseIsOptInHomeOnlyAndOmitsAllDebugDetails() = runBlocking {
        registry.registerEngine(engine)
        val preexisting = engine.openTab(TianXuanNewTab.URL, true)
        bus.publish(BrowserEvent.PageChanged(preexisting.tabId, TianXuanNewTab.URL, "SECRET"))
        val initial = surface.render(registry)
        assertFalse(initial["canInspectHome"] as Boolean)
        val oldKey = initial["active"] as Int
        assertTrue(runCatching { send("inspectHome", oldKey) }.exceptionOrNull() is BrowserRejected)
        send("newTab", oldKey)
        val opened = engine.activeTab()!!
        bus.publish(BrowserEvent.PageChanged(opened.tabId, TianXuanNewTab.URL, "SECRET"))
        val event = surface.render(registry)
        val key = event["active"] as Int
        assertEquals(true, event["canInspectHome"])
        assertEquals("unconfirmed", send("inspectHome", key)["pause"])
        bus.publish(BrowserEvent.DebugPaused(opened.tabId, DebugPausedState(opened.tabId, "SECRET")))
        assertEquals(mapOf("v" to 1, "pause" to "paused"), send("inspectHome", key))
        assertNotNull(bus.debugPausedOf(opened.tabId))
        assertFalse(surface.render(registry).toString().contains("SECRET"))
        bus.publish(BrowserEvent.PageChanged(opened.tabId, "about:blank", "SECRET"))
        assertTrue(runCatching { send("inspectHome", key) }.exceptionOrNull() is BrowserRejected)
    }
}
