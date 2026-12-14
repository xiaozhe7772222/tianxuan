package top.wkbin.tianxuan.flutter

import android.content.Context
import android.view.View
import android.webkit.WebView
import android.widget.FrameLayout
import io.flutter.plugin.platform.PlatformView
import java.util.IdentityHashMap
import top.wkbin.tianxuan.core.browser.BrowserFamily
import top.wkbin.tianxuan.core.browser.TianXuanNewTab
import top.wkbin.tianxuan.runtime.browser.BrowserEngine
import top.wkbin.tianxuan.runtime.browser.BrowserRegistry
import top.wkbin.tianxuan.runtime.browser.BrowserSessionToken
import top.wkbin.tianxuan.runtime.browser.InAppBrowserViewProvider

/** A disposable, main-thread lease on the existing engine. The runtime, not Flutter, owns WebViews. */
internal class BrowserSurface(
    context: Context,
    val id: Int,
    private val visibility: (BrowserSurface, Boolean) -> Unit,
) : PlatformView {
    private val frame = FrameLayout(context)
    private val handles = IdentityHashMap<BrowserSessionToken, Int>()
    private var nextHandle = 1
    private var disposed = false
    private var borrowed: WebView? = null
    private var home: BrowserSessionToken? = null
    private var boundEngine: BrowserEngine? = null

    override fun getView(): View = frame
    override fun onFlutterViewAttached(flutterView: View) {
        if (!disposed) visibility(this, true)
    }

    override fun onFlutterViewDetached() {
        visibility(this, false)
        release()
    }

    override fun dispose() {
        if (disposed) return
        disposed = true
        onFlutterViewDetached()
    }

    fun release() {
        detach()
        handles.clear()
        boundEngine = null
        home = null
    }

    private fun detach() {
        borrowed?.let { if (it.parent === frame) frame.removeView(it) }
        borrowed = null
    }

    private fun borrow(view: WebView?): Boolean {
        if (view !== borrowed) detach()
        if (view == null) return true
        if (view.parent != null && view.parent !== frame) {
            detach() // Never remove a WebView belonging to a different pane.
            return false
        }
        if (view.parent == null) frame.addView(view, FrameLayout.LayoutParams(-1, -1))
        borrowed = view
        return true
    }

    suspend fun render(registry: BrowserRegistry): Map<String, Any?> {
        val engine = registry.get(BrowserFamily.IN_APP)
        if (boundEngine !== engine) release()
        if (disposed || engine !is InAppBrowserViewProvider || !engine.descriptor.healthy) {
            release()
            return status("unavailable")
        }
        boundEngine = engine
        val tabs = engine.listTabs().sortedBy { it.createdAt }
        val active = engine.activeTab()
        val view = engine.activeWebView()
        if (disposed || engine !== boundEngine || engine !== registry.get(BrowserFamily.IN_APP) ||
            active !== engine.activeTab() || (active == null) != (view == null) ||
            active != null && tabs.none { it === active }
        ) {
            detach()
            return status("unavailable")
        }
        if (!borrow(view)) return status("busy")
        handles.keys.removeAll { key -> tabs.none { key === it } }
        if (tabs.none { it === home }) home = null
        val entries = tabs.map { token ->
            val origin = if (token === active) view?.url else engine.eventBus.urlOf(token.tabId)
            mapOf(
                "key" to handles.getOrPut(token) { nextHandle++ },
                "origin" to BrowserAddress.origin(origin),
            )
        }
        return status(if (active == null) "empty" else "ready") + mapOf(
            "active" to (handles[active] ?: 0),
            "tabs" to entries,
            "canBack" to (view?.canGoBack() == true),
            "canForward" to (view?.canGoForward() == true),
            "progress" to view?.progress?.coerceIn(0, 100),
            "canInspectHome" to (active != null && view != null && eligible(engine, active, view)),
        )
    }

    private fun eligible(engine: BrowserEngine, tab: BrowserSessionToken, view: WebView) =
        home === tab && view.url == TianXuanNewTab.URL &&
            engine.eventBus.urlOf(tab.tabId) == TianXuanNewTab.URL &&
            !view.canGoBack() && !view.canGoForward() && view.progress == 100

    fun status(name: String) = pageStatus(id, name)

    suspend fun act(command: BrowserCommand, registry: BrowserRegistry): Map<String, Any?> {
        val engine = registry.get(BrowserFamily.IN_APP) ?: stale()
        if (disposed || engine !== boundEngine || command.view != id ||
            engine !is InAppBrowserViewProvider || !engine.descriptor.healthy
        ) stale()
        val active = engine.activeTab()
        val view = engine.activeWebView()
        if (active !== engine.activeTab() || view !== borrowed ||
            (active == null) != (view == null) || view != null && view.parent !== frame ||
            (if (active == null) 0 else handles[active]) != command.active
        ) stale()
        when (command.action) {
            "selectTab" -> {
                val target = handles.entries.firstOrNull { it.value == command.target }?.key ?: stale()
                if (target !== active) engine.setActiveTab(target)
            }
            "newTab" -> {
                val opened = engine.openTab(TianXuanNewTab.URL, activate = true)
                if (engine === boundEngine && !disposed) home = opened
            }
            "open" -> {
                val address = command.url ?: stale()
                if (active === home) home = null
                if (active == null) engine.openTab(address, activate = true) else engine.navigate(active, address)
            }
            "back" -> if (!engine.back(active ?: stale())) stale()
            "forward" -> if (!engine.forward(active ?: stale())) stale()
            "refresh" -> engine.refresh(active ?: stale())
            "closeTab" -> engine.closeTab(active ?: stale())
            "inspectHome" -> {
                if (active == null || view == null || !eligible(engine, active, view)) stale()
                // A null record is not proof of a running debugger.
                val paused = engine.eventBus.debugPausedOf(active.tabId) != null
                return mapOf("v" to 1, "pause" to if (paused) "paused" else "unconfirmed")
            }
            else -> stale()
        }
        return mapOf("v" to 1, "accepted" to true)
    }

    private fun stale(): Nothing = throw BrowserRejected("stale_page")
}

internal fun pageStatus(view: Int, name: String): Map<String, Any?> = mapOf(
    "v" to 1, "kind" to "page", "view" to view, "status" to name,
)
