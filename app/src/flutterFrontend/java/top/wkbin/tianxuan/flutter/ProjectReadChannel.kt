package top.wkbin.tianxuan.flutter

import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import top.wkbin.tianxuan.runtime.WorkspaceProject

/** No host paths, command/byte payloads or native session identifiers. */
internal fun projectReadId(arguments: Any?): String? {
    val map = arguments as? Map<*, *> ?: return null
    if (map.size != 2 || map["v"] != 1) return null
    return (map["projectId"] as? String)?.takeIf { id ->
        id.isNotBlank() && id.length <= 256 &&
            id.none { it.isISOControl() || it == '/' || it == '\\' }
    }
}

internal class LocalReadFailure(val code: String) : Exception()

internal class LocalRead(
    val fields: Map<String, Any>,
    val stillCurrent: () -> Boolean = { true },
)

/** Each endpoint has exactly one operation. Never send exceptions, paths or logs as errors. */
internal class ProjectReadChannel(
    engine: FlutterEngine,
    endpoint: String,
    private val operation: String,
    private val workspace: WorkspaceBridge,
    private val owner: LifecycleOwner,
    private val read: suspend (WorkspaceProject) -> LocalRead,
) : MethodChannel.MethodCallHandler, DefaultLifecycleObserver, AutoCloseable {
    private val channel = MethodChannel(engine.dartExecutor.binaryMessenger, "top.wkbin.tianxuan.front/$endpoint")
    private var pending: Job? = null
    private var closed = false

    init {
        channel.setMethodCallHandler(this)
        owner.lifecycle.addObserver(this)
    }

    private fun visible() = !closed && owner.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (call.method != operation) return result.notImplemented()
        val id = projectReadId(call.arguments) ?: return result.error("bad_request", null, null)
        if (!visible()) return result.error("inactive", null, null)
        pending?.cancel()
        pending = owner.lifecycleScope.launch {
            try {
                val project = workspace.authorize(id) ?: throw LocalReadFailure("stale")
                ensureActive()
                val data = read(project)
                ensureActive()
                val current = workspace.authorize(id)
                ensureActive()
                // Directory size can change during a read without changing project identity.
                if (!visible() || current?.copy(sizeBytes = 0) != project.copy(sizeBytes = 0) ||
                    !data.stillCurrent()
                ) throw LocalReadFailure("stale")
                result.success(data.fields + mapOf("v" to 1, "projectId" to id))
            } catch (cancelled: CancellationException) {
                if (!closed) result.error("stale", null, null)
                throw cancelled
            } catch (expected: LocalReadFailure) {
                result.error(expected.code, null, null)
            } catch (_: Exception) {
                result.error("unavailable", null, null)
            }
        }
    }

    override fun onStop(owner: LifecycleOwner) {
        pending?.cancel()
    }

    override fun onDestroy(owner: LifecycleOwner) = close()

    override fun close() {
        if (closed) return
        closed = true
        channel.setMethodCallHandler(null)
        owner.lifecycle.removeObserver(this)
        pending?.cancel()
        pending = null
    }
}
