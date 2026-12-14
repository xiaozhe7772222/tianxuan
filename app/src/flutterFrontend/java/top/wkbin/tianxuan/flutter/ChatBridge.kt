package top.wkbin.tianxuan.flutter

import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.koin.core.Koin
import top.wkbin.tianxuan.core.database.HarnessRuntimeRepository
import top.wkbin.tianxuan.core.database.HarnessSessionRepository
import top.wkbin.tianxuan.core.database.WorkflowRepository
import top.wkbin.tianxuan.core.model.workflow.BuiltinWorkflows
import top.wkbin.tianxuan.harness.HarnessLoop
import top.wkbin.tianxuan.harness.knowledge.KnowledgeManager
import top.wkbin.tianxuan.harness.knowledge.isPersonalDocument
import top.wkbin.tianxuan.harness.session.SessionTreeStore
import top.wkbin.tianxuan.harness.workflow.WorkflowRunManager

/** Viewing a thread must not call loadSession(), which moves the native
 * foreground and can resume a previously suspended operation. */
class ChatBridge private constructor(
    engine: FlutterEngine,
    private val owner: LifecycleOwner,
    private val koin: Koin,
) : EventChannel.StreamHandler, MethodChannel.MethodCallHandler, AutoCloseable {
    companion object {
        private const val CHANNEL = "top.wkbin.tianxuan.front/chat"
        fun attach(engine: FlutterEngine, owner: LifecycleOwner, koin: Koin): ChatBridge =
            ChatBridge(engine, owner, koin)
    }

    private val methods = MethodChannel(engine.dartExecutor.binaryMessenger, CHANNEL)
    private val events = EventChannel(engine.dartExecutor.binaryMessenger, "$CHANNEL-events")
    private val projection by lazy { DeskProjection(koin.get()) }
    private val loop by lazy { koin.get<HarnessLoop>() }
    private val sessions by lazy { koin.get<HarnessSessionRepository>() }
    private val lanes by lazy { koin.get<HarnessRuntimeRepository>() }
    private val knowledge by lazy { koin.get<KnowledgeManager>() }
    private val definitions by lazy { koin.get<WorkflowRepository>() }
    private val builtins by lazy { BuiltinWorkflows.all }
    private val runs by lazy { koin.get<WorkflowRunManager>() }
    private val requestedSession = MutableStateFlow<String?>(null)
    private val requestedWorkflow = MutableStateFlow<String?>(null)
    private var scope: CoroutineScope? = null
    private var watching: Job? = null
    private var transcript: Job? = null
    private var search: Job? = null
    private val revision = AtomicLong()
    private var sessionIndex: DeskIndex? = null
    private var workflowIndex: DeskIndex? = null
    private var libraryIndex: DeskIndex? = null

    init {
        methods.setMethodCallHandler(this)
        events.setStreamHandler(this)
    }

    override fun onListen(arguments: Any?, sink: EventChannel.EventSink) {
        onCancel(null)
        if (arguments != mapOf("v" to 1)) {
            sink.error("protocol", null, null)
            return
        }
        watching = owner.lifecycleScope.launch {
            owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
                val lease = this
                scope = lease
                fun emit(event: DeskEvent) {
                    if (scope === lease && lease.isActive) sink.success(event)
                }
                emit(deskEvent("reset"))
                try {
                    observe("sessions", ::emit, {
                        combine(sessions.observeAll(), loop.sessionRunStates, requestedSession, loop.currentSessionId) {
                                rows, states, preferred, foreground ->
                            projection.sessions(rows, states, preferred, foreground)
                        }
                    }) { index ->
                        val changed = sessionIndex?.selected != index.selected
                        sessionIndex = index
                        emit(index.event)
                        if (changed) {
                            transcript?.cancel()
                            transcript = index.selected?.let { watchTranscript(it, ::emit) }
                        }
                    }
                    observe("workflows", ::emit, {
                        // On a first launch the original VM may not have seeded Room yet.
                        // Use its canonical catalog, never writing on behalf of a preview.
                        val catalog = definitions.observeDefinitions().map { stored ->
                            val ids = stored.mapTo(mutableSetOf()) { it.id }
                            stored + builtins.filterNot { it.id in ids }
                        }
                        combine(catalog, runs.activeRuns, requestedWorkflow) { defs, active, preferred ->
                            projection.workflows(defs, active, preferred)
                        }
                    }) {
                        workflowIndex = it
                        emit(it.event)
                    }
                    observe("documents", ::emit, {
                        knowledge.documents.map { rows -> rows.filter { it.isPersonalDocument() } }
                            .distinctUntilChanged().map { rows -> projection.documents(rows, revision.incrementAndGet()) }
                    }) {
                        search?.cancel()
                        libraryIndex = it
                        emit(it.event)
                    }
                    awaitCancellation()
                } finally {
                    if (scope === lease) {
                        clear()
                        sink.success(deskEvent("reset"))
                    }
                }
            }
        }
    }

    private fun CoroutineScope.observe(
        pane: String,
        emit: (DeskEvent) -> Unit,
        load: () -> Flow<DeskIndex>,
        apply: (DeskIndex) -> Unit,
    ) = launch {
        try {
            load().distinctUntilChanged().flowOn(Dispatchers.Default).collect { if (isActive) apply(it) }
        } catch (cancel: CancellationException) {
            throw cancel
        } catch (_: Exception) {
            if (isActive) {
                when (pane) {
                    "sessions" -> { sessionIndex = null; transcript?.cancel() }
                    "workflows" -> workflowIndex = null
                    "documents" -> { libraryIndex = null; search?.cancel() }
                }
                emit(deskEvent("unavailable", "pane" to pane))
            }
        }
    }

    private fun CoroutineScope.watchTranscript(id: String, emit: (DeskEvent) -> Unit): Job = launch {
        try {
            val row = sessions.findById(id)
            check(row != null && projection.allowedSession(row) && row.id == id)
            // SessionTreeStore.load initializes a missing lane. Do not invoke that
            // path for an untouched conversation; start watching when one exists.
            lanes.observeLanes(id).map { rows ->
                rows.any { it.sessionId == id && it.name == SessionTreeStore.MAIN_LANE }
            }.distinctUntilChanged().collectLatest { exists ->
                if (!exists) {
                    if (sessionIndex?.selected == id) emit(projection.transcript(id, emptyList()))
                    return@collectLatest
                }
                loop.prepareRemoteSession(id)
                loop.messagesForSession(id)
                    .map { projection.transcript(id, it) }
                    .distinctUntilChanged()
                    .onEach { delay(72) }
                    .flowOn(Dispatchers.Default)
                    .collect { if (isActive && sessionIndex?.selected == id) emit(it) }
            }
        } catch (cancel: CancellationException) {
            throw cancel
        } catch (_: Exception) {
            if (isActive && sessionIndex?.selected == id) {
                emit(deskEvent("unavailable", "pane" to "transcript", "owner" to id))
            }
        }
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        val args = call.arguments as? Map<*, *>
        if (args == null || args["v"] != 1) return result.error("protocol", null, null)
        if (call.method == "probe" && args.size == 1) return result.success(deskEvent("ready"))
        val lease = scope?.takeIf { it.isActive } ?: return result.error("inactive", null, null)
        val id = args["id"] as? String
        fun accept() = result.success(deskEvent("accepted"))
        fun reject() = result.error("invalid", null, null)
        when (call.method) {
            "watchSession" -> {
                if (args.size != 2 || id == null || sessionIndex?.ids?.contains(id) != true) return reject()
                requestedSession.value = id
                accept()
            }
            "watchWorkflow" -> {
                if (args.size != 2 || id == null || workflowIndex?.ids?.contains(id) != true) return reject()
                requestedWorkflow.value = id
                accept()
            }
            "renameSession" -> {
                val title = (args["title"] as? String)?.trim() ?: return reject()
                val updated = args["updated"].integer() ?: return reject()
                if (args.size != 4 || id == null || sessionIndex?.selected != id ||
                    title.length !in 1..80 || title.any { it.isISOControl() }
                ) return reject()
                lease.reply(result) {
                    val row = sessions.findById(id)
                    check(row != null && row.id == id && projection.allowedSession(row) && row.updatedAt == updated)
                    check(sessionIndex?.selected == id && scope === lease)
                    loop.renameSession(id, title)
                    deskEvent("accepted")
                }
            }
            "searchLocal" -> {
                val query = args["query"] as? String ?: return reject()
                val index = libraryIndex ?: return reject()
                val version = revision.get()
                if (args.keys != setOf("v", "query", "id", "revision") ||
                    (args["id"] != null && id == null) ||
                    args["revision"].integer() != version || index.event["revision"] != version
                ) return reject()
                val input = projection.searchInput(query, id, index.ids) ?: return reject()
                search?.cancel()
                search = lease.reply(result) {
                    val matches = knowledge.search(input, 5)
                    val event = withContext(Dispatchers.Default) { projection.matches(matches, id, version) }
                    check(libraryIndex === index && version == revision.get())
                    event
                }
            }
            else -> result.notImplemented()
        }
    }

    private fun Any?.integer(): Long? = when (this) {
        is Int -> toLong()
        is Long -> this
        else -> null
    }

    private fun CoroutineScope.reply(
        result: MethodChannel.Result,
        action: suspend () -> DeskEvent,
    ): Job = launch(start = CoroutineStart.UNDISPATCHED) {
        val outcome = try {
            action()
        } catch (cancel: CancellationException) {
            result.error("inactive", null, null)
            throw cancel
        } catch (_: Exception) {
            result.error("unavailable", null, null)
            return@launch
        }
        if (isActive && scope === this@reply) result.success(outcome) else result.error("inactive", null, null)
    }

    private fun clear() {
        scope = null
        transcript?.cancel()
        transcript = null
        search?.cancel()
        search = null
        sessionIndex = null
        workflowIndex = null
        libraryIndex = null
    }

    override fun onCancel(arguments: Any?) {
        clear()
        watching?.cancel()
        watching = null
    }

    override fun close() {
        onCancel(null)
        events.setStreamHandler(null)
        methods.setMethodCallHandler(null)
    }
}
