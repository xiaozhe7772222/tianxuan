package top.wkbin.tianxuan.flutter

import android.content.Context
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import java.lang.ref.WeakReference
import java.util.WeakHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import top.wkbin.tianxuan.core.datastore.RuntimePreferences
import top.wkbin.tianxuan.runtime.LinuxRuntime
import top.wkbin.tianxuan.runtime.browser.BrowserRegistry

class BrowserBridge private constructor(
    engine: FlutterEngine,
    private val registry: BrowserRegistry,
    private val environment: EnvironmentFeed,
    private val owner: LifecycleOwner,
    private val factory: BrowserFactory,
) : AutoCloseable, EventChannel.StreamHandler, MethodChannel.MethodCallHandler, DefaultLifecycleObserver {

    companion object {
        // Flutter has no unregisterViewFactory. One weak host attachment per engine across recreation.
        private val factories = WeakHashMap<FlutterEngine, BrowserFactory>()

        fun <T> attach(
            engine: FlutterEngine,
            registry: BrowserRegistry,
            runtime: LinuxRuntime,
            runtimePreferences: RuntimePreferences,
            activity: T,
        ): BrowserBridge where T : Context, T : LifecycleOwner {
            check(activity.lifecycle.currentState != Lifecycle.State.DESTROYED)
            val factory = factories.getOrPut(engine) {
                BrowserFactory().also {
                    check(engine.platformViewsController.registry.registerViewFactory(BROWSER_VIEW, it))
                }
            }
            factory.owner?.get()?.close()
            val feed = EnvironmentFeed(activity.applicationContext, runtime, runtimePreferences)
            return BrowserBridge(engine, registry, feed, activity, factory)
        }
    }

    private val methods = MethodChannel(engine.dartExecutor.binaryMessenger, BROWSER_CHANNEL)
    private val events = EventChannel(engine.dartExecutor.binaryMessenger, "$BROWSER_CHANNEL-events")
    private val current = MutableStateFlow<BrowserSurface?>(null)
    private var listener: Job? = null
    private var action: Job? = null
    private var sink: EventChannel.EventSink? = null
    private var lastPage: Map<String, Any?>? = null
    private var closed = false

    init {
        factory.owner = WeakReference(this)
        methods.setMethodCallHandler(this)
        events.setStreamHandler(this)
        owner.lifecycle.addObserver(this)
    }

    internal fun visible(surface: BrowserSurface, visible: Boolean) {
        if (closed || !visible && current.value !== surface) return
        val next = if (visible) surface else null
        if (next === current.value) return
        action?.cancel()
        current.value?.release()
        current.value = next
    }

    override fun onListen(arguments: Any?, events: EventChannel.EventSink) {
        cancelStream()
        if (closed || arguments != mapOf("v" to 1)) {
            events.error("invalid_request", null, null)
            return
        }
        sink = events
        listener = owner.lifecycleScope.launch {
            owner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
                environment.refreshPermissions()
                launch { environment.events.collect { if (sink === events) events.success(it) } }
                current.collectLatest { surface ->
                    if (surface == null) {
                        emitPage(pageStatus(-1, "detached"))
                    } else {
                        // Only while subscribed, mounted, and started. History/progress may have no event.
                        while (currentCoroutineContext().isActive) {
                            redraw(surface)
                            delay(450)
                        }
                    }
                }
            }
        }
    }

    private suspend fun redraw(surface: BrowserSurface) {
        val state = try {
            surface.render(registry)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            surface.release()
            surface.status("unavailable")
        }
        if (current.value === surface && currentCoroutineContext().isActive) emitPage(state)
    }

    private fun emitPage(state: Map<String, Any?>) {
        if (state == lastPage || sink == null) return
        lastPage = state
        sink?.success(state)
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (closed || sink == null || !owner.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
            return result.error("inactive", null, null)
        }
        if (action?.isActive == true) return result.error("pending", null, null)
        val command = try {
            BrowserCommand.parse(call.method, call.arguments)
        } catch (rejected: BrowserRejected) {
            return result.error(rejected.code, null, null)
        }
        if (command.action == "refreshPermissions") {
            environment.refreshPermissions()
            return result.success(mapOf("v" to 1, "accepted" to true))
        }
        val surface = current.value ?: return result.error("inactive", null, null)
        action = owner.lifecycleScope.launch {
            val answer = try {
                val response = surface.act(command, registry)
                if (current.value === surface) redraw(surface)
                response
            } catch (rejected: BrowserRejected) {
                return@launch result.error(rejected.code, null, null)
            } catch (cancelled: CancellationException) {
                if (!closed) result.error("inactive", null, null)
                throw cancelled
            } catch (_: Exception) {
                return@launch result.error("unavailable", null, null)
            }
            if (!closed && isActive) result.success(answer)
        }
    }

    override fun onResume(owner: LifecycleOwner) {
        if (sink != null) environment.refreshPermissions()
    }

    override fun onStop(owner: LifecycleOwner) {
        action?.cancel()
        current.value?.release()
        lastPage = null
    }

    private fun cancelStream() {
        sink = null
        listener?.cancel()
        listener = null
        action?.cancel()
        current.value?.release()
        lastPage = null
    }

    override fun onCancel(arguments: Any?) = cancelStream()
    override fun onDestroy(owner: LifecycleOwner) = close()

    override fun close() {
        if (closed) return
        closed = true
        cancelStream()
        current.value = null
        owner.lifecycle.removeObserver(this)
        methods.setMethodCallHandler(null)
        events.setStreamHandler(null)
        factory.owner = null
    }
}

private class BrowserFactory : PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    var owner: WeakReference<BrowserBridge>? = null

    override fun create(context: Context, viewId: Int, args: Any?): PlatformView {
        val lease = if (args == mapOf("v" to 1)) owner else null
        val surface = BrowserSurface(context, viewId) { target, visible ->
            lease?.get()?.visible(target, visible)
        }
        lease?.get()?.visible(surface, true)
        return surface
    }
}
