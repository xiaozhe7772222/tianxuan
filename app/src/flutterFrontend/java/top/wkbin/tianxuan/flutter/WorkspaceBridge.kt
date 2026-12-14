package top.wkbin.tianxuan.flutter

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Environment
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.core.database.WorkspaceRepository
import top.wkbin.tianxuan.runtime.WorkspaceManager
import top.wkbin.tianxuan.runtime.WorkspaceProject

/** Register once per Flutter engine from the main thread. Close before destroying the engine. */
class WorkspaceBridge internal constructor(
    messenger: BinaryMessenger,
    private val access: WorkspaceAccess,
    private val owner: LifecycleOwner,
    private val dispatcher: CoroutineDispatcher = Dispatchers.Main.immediate,
) : EventChannel.StreamHandler, DefaultLifecycleObserver, AutoCloseable {
    companion object {
        private const val NAME = "top.wkbin.tianxuan.front/workspace"
        fun attach(
            engine: FlutterEngine,
            workspaceManager: WorkspaceManager,
            workspaceRepository: WorkspaceRepository,
            lifecycleOwner: LifecycleOwner,
        ): WorkspaceBridge {
            val context = (lifecycleOwner as? Context)?.applicationContext
            val access = WorkspaceAccess(workspaceManager, workspaceRepository) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) Environment.isExternalStorageManager()
                else context?.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) ==
                    PackageManager.PERMISSION_GRANTED
            }
            return WorkspaceBridge(engine.dartExecutor.binaryMessenger, access, lifecycleOwner)
        }
    }

    private val methods = MethodChannel(messenger, NAME)
    private val events = EventChannel(messenger, "$NAME-events")
    private var closed = false
    private var session: WorkspaceSession? = null
    private var sink: EventChannel.EventSink? = null
    private var active: CoroutineScope? = null
    private var monitor: Job? = null
    private var pending = false
    private var ready = false

    init {
        check(owner.lifecycle.currentState != Lifecycle.State.DESTROYED)
        methods.setMethodCallHandler(::receive)
        events.setStreamHandler(this)
        owner.lifecycle.addObserver(this)
    }

    override fun onListen(arguments: Any?, events: EventChannel.EventSink) {
        onCancel(null)
        if (closed || arguments != mapOf("v" to WorkspaceRequest.VERSION)) {
            events.error("bad_request", null, null)
            events.endOfStream()
            return
        }
        sink = events
        session = WorkspaceSession(access)
        if (owner.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) start()
    }

    override fun onStart(owner: LifecycleOwner) = start()
    override fun onStop(owner: LifecycleOwner) = stop()
    override fun onDestroy(owner: LifecycleOwner) = close()

    private fun start() {
        if (closed || active != null) return
        val cursor = session ?: return
        val stream = sink ?: return
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        active = scope
        observe(scope, cursor, stream)
    }

    private fun observe(scope: CoroutineScope, cursor: WorkspaceSession, stream: EventChannel.EventSink) {
        monitor = scope.launch {
            cursor.observe { frame ->
                if (active === scope && session === cursor && sink === stream) {
                    ready = true
                    stream.success(frame.encode())
                }
            }
        }
    }

    private fun stop() {
        val prior = active
        active = null
        ready = false
        pending = false
        monitor = null
        prior?.cancel()
    }

    override fun onCancel(arguments: Any?) {
        stop()
        sink = null
        session = null
    }

    /** A peer must re-authorize after async work and before returning any results to Dart. */
    suspend fun authorize(projectId: String): WorkspaceProject? = withContext(dispatcher) {
        val scope = active ?: return@withContext null
        val cursor = session ?: return@withContext null
        if (!ready) return@withContext null
        cursor.authorize(projectId)?.takeIf { scope === active && cursor === session && ready }
    }

    private fun receive(call: MethodCall, result: MethodChannel.Result) {
        val scope = active
        val cursor = session
        val stream = sink
        val request = WorkspaceRequest.decode(call.method, call.arguments)
        when {
            request == null -> result.error("bad_request", null, null)
            scope == null || cursor == null || stream == null || !ready -> result.error("inactive", null, null)
            request.session != cursor.id -> result.error("stale", null, null)
            pending -> result.error("busy", null, null)
            else -> {
                pending = true
                scope.launch(start = CoroutineStart.UNDISPATCHED) {
                    val frame = try {
                        cursor.handle(request)
                    } catch (cancelled: CancellationException) {
                        result.error("inactive", null, null)
                        throw cancelled
                    } catch (_: Exception) {
                        result.error("unavailable", null, null)
                        return@launch
                    } finally {
                        if (scope === active) pending = false
                    }
                    if (scope === active && cursor === session) {
                        result.success(frame.encode())
                        if (monitor?.isActive != true && request.action == WorkspaceAction.Refresh) {
                            observe(scope, cursor, stream)
                        }
                    } else result.error("inactive", null, null)
                }
            }
        }
    }

    override fun close() {
        if (closed) return
        closed = true
        owner.lifecycle.removeObserver(this)
        onCancel(null)
        methods.setMethodCallHandler(null)
        events.setStreamHandler(null)
    }
}
