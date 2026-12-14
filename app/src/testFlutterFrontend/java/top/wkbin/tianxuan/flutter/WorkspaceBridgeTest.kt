package top.wkbin.tianxuan.flutter

import android.content.ContextWrapper
import android.content.pm.ApplicationInfo
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.FlutterException
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.StandardMethodCodec
import java.io.File
import java.nio.ByteBuffer
import java.nio.file.Files
import kotlin.coroutines.ContinuationInterceptor
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import top.wkbin.tianxuan.core.database.WorkspaceEntity
import top.wkbin.tianxuan.core.database.WorkspaceRepository
import top.wkbin.tianxuan.runtime.ElfInspector
import top.wkbin.tianxuan.runtime.RuntimePathManager
import top.wkbin.tianxuan.runtime.WorkspaceManager
import top.wkbin.tianxuan.runtime.rootfs.RootfsValidator
import top.wkbin.tianxuan.template.ProjectTemplateEngine

/** Real Flutter codecs, lifecycle, manager, file service and editor; in-memory registry and transport. */
class WorkspaceBridgeTest {
    @get:Rule val temp = TemporaryFolder()

    private fun fixture(block: suspend Harness.() -> Unit) = runBlocking {
        val dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher
        val harness = Harness(temp.newFolder("app"), dispatcher)
        try {
            withTimeout(15_000) { harness.block() }
        } finally {
            harness.bridge.close()
        }
    }

    @Test fun emptyLaunchDoesNotRegisterDirectoriesAndResumesAfterNativeImport() = fixture {
        repo.rows.value = emptyList()
        connect()
        assertTrue(frame.rows("projects").isEmpty())
        call("refresh")
        assertTrue(frame.rows("projects").isEmpty())
        assertTrue(repo.rows.value.isEmpty())
        lifecycle.currentState = Lifecycle.State.CREATED
        repo.rows.value = listOf(entity)
        lifecycle.currentState = Lifecycle.State.STARTED
        update()
        assertEquals("本地", frame.rows("projects").single()["name"])
        assertFalse(frame.toString().contains(root.absolutePath))
    }

    @Test fun typedActionsRoundTripToOriginalFileAndRetireOldVersions() = fixture {
        connect()
        val project = projectId()
        assertNull(bridge.authorize(project))
        call("select", "projectId" to project)
        assertEquals(root.path, bridge.authorize(project)?.path)
        open("源文件")
        open(" 说明 .txt")
        assertEquals("原文", frame.preview()["text"])
        val before = frame.preview()["id"]
        call("save", "previewId" to before, "text" to "中文 + ✓")
        assertNull(frame["error"])
        assertNotEquals(before, frame.preview()["id"])
        assertEquals("中文 + ✓", original.readText())
        call("save", "previewId" to before, "text" to "不能重放")
        assertEquals("STALE", frame["error"])
        assertEquals("中文 + ✓", original.readText())
        save("")
        assertEquals("", original.readText())
        save("第三次")
        assertEquals("第三次", original.readText())
        call("back")
        call("back")
        call("back")
        assertNull(frame["selectedId"])
        assertNull(bridge.authorize(project))
        assertNotEquals(project, projectId())
        assertEquals(listOf(" 说明 .txt"), original.parentFile!!.list()!!.toList())
        assertEquals(listOf(entity), repo.rows.value)
    }

    @Test fun conflictOnSameSizeExternalEditKeepsNewerBytesAndDraftHandle() = fixture {
        edit()
        val before = frame.preview()["id"]
        val mtime = original.lastModified()
        original.writeText("新文")
        original.setLastModified(mtime)
        save("旧稿")
        assertEquals("CONFLICT", frame["error"])
        assertEquals(before, frame.preview()["id"])
        assertEquals("新文", original.readText())
        assertFalse(frame.toString().contains(original.path))
    }

    @Test fun invalidUtf8BinaryAndOversizedWritesNeverBecomeSilentSuccess() = fixture {
        root.resolve("bad").writeBytes(byteArrayOf(0xc3.toByte(), 0x28))
        root.resolve("nulls").writeText("a\u0000b")
        connect()
        select()
        open("bad")
        assertEquals("READ", frame["error"])
        assertNull(frame["preview"])
        open("nulls")
        assertEquals("READ", frame["error"])
        open("源文件")
        open(" 说明 .txt")
        save("中".repeat(1_400_000))
        assertEquals("LIMIT", frame["error"])
        assertEquals("原文", original.readText())
    }

    @Test fun traversalAliasExtraKeysAndArbitraryMethodsAreRejected() = fixture {
        connect()
        val raw = request() + ("projectId" to projectId())
        for (args in listOf(
            raw + ("path" to "../外部"),
            raw + ("projectId" to "sdcard"),
            raw + ("projectId" to entity.name),
            raw + ("v" to 2),
            raw + ("revision" to 1.0),
        )) assertEquals("bad_request", error("select", args))
        assertEquals("bad_request", error("execute", request()))
        assertEquals("bad_request", error("save", request() + ("text" to "bad")))
        assertNull(frame["selectedId"])
        assertEquals("原文", original.readText())
    }

    @Test fun rootAliasSymlinkAndSameNameReplacementAreNotCapabilities() = fixture {
        val outside = root.parentFile!!.resolve("外部").apply { mkdir() }
        outside.resolve("hidden").writeText("not a project")
        Files.createSymbolicLink(root.resolve("shortcut").toPath(), outside.toPath())
        repo.rows.value = listOf(entity, WorkspaceEntity("sdcard", outside.path, 10))
        connect()
        assertEquals(1, frame.rows("projects").size)
        select()
        assertEquals(listOf("源文件"), frame.rows("entries").map { it["name"] })
        open("源文件")
        original.renameTo(original.parentFile!!.resolve("saved"))
        original.writeText("其他内容")
        open(" 说明 .txt")
        assertEquals("STALE", frame["error"])
        assertNull(frame["preview"])
        assertFalse(frame.toString().contains("其他内容"))
    }

    @Test fun sameAliasRebindRevokesGitCapabilityAndDocument() = fixture {
        edit()
        val old = frame
        val id = projectId()
        repo.rows.value = listOf(entity.copy(createdAt = entity.createdAt + 1))
        update()
        assertEquals("CHANGED", frame["error"])
        assertNull(frame["selectedId"])
        assertNull(frame["preview"])
        assertNull(bridge.authorize(id))
        assertNotEquals(id, projectId())
        call("save", "previewId" to old.preview()["id"], "text" to "forbidden")
        assertEquals("STALE", frame["error"])
        assertEquals("原文", original.readText())
    }

    @Test fun staleRevisionCannotNavigateOrResurrectPreviousPage() = fixture {
        repeat(130) { root.resolve("file$it").writeText("test") }
        connect()
        select()
        val page = request()
        assertEquals(128, frame.rows("entries").size)
        assertEquals(true, frame["hasNext"])
        val retired = frame.rows("entries").first()["id"]
        call("next")
        assertEquals(3, frame.rows("entries").size)
        assertEquals(false, frame["hasNext"])
        updateFrom(bus.receive(METHOD, "back", page))
        assertEquals("STALE", frame["error"])
        call("open", "entryId" to retired)
        assertEquals("STALE", frame["error"])
        call("previous")
        assertEquals(0, frame["page"])
    }

    @Test fun stopDuringLookupCancelsWorkAndDestroyDetachesBothChannels() = fixture {
        connect()
        val id = projectId()
        val before = request() + ("projectId" to id)
        val blocker = CompletableDeferred<Unit>()
        repo.pause = blocker
        coroutineScope {
            val work = async { error("select", before) }
            repo.entered.await()
            assertEquals("busy", error("select", before))
            lifecycle.currentState = Lifecycle.State.CREATED
            assertEquals("inactive", work.await())
        }
        assertNull(bridge.authorize(id))
        repo.pause = null
        blocker.complete(Unit)
        lifecycle.currentState = Lifecycle.State.STARTED
        update()
        assertNull(frame["selectedId"])
        lifecycle.currentState = Lifecycle.State.DESTROYED
        bridge.close()
        assertTrue(bus.handlers.isEmpty())
        assertEquals(0, lifecycle.observerCount)
    }

    @Test fun unsubscribeAndRelistenDoNotReplayPreviousCursor() = fixture {
        edit()
        val session = frame["session"]
        val prev = request()
        val project = projectId()
        bus.receive(EVENT, "cancel", null)
        assertEquals("inactive", error("back", prev))
        assertNull(bridge.authorize(project))
        bus.receive(EVENT, "listen", mapOf("v" to 1))
        update()
        assertNotEquals(session, frame["session"])
        assertNull(frame["selectedId"])
        assertNull(frame["preview"])
        assertEquals("stale", error("back", prev))
    }

    private class Harness(base: File, dispatcher: CoroutineDispatcher) : LifecycleOwner {
        override val lifecycle = LifecycleRegistry.createUnsafe(this)
        val bus = Bus()
        private val context = object : ContextWrapper(null) {
            override fun getFilesDir() = base
            override fun getApplicationInfo() = ApplicationInfo().apply { nativeLibraryDir = base.path }
        }
        private val paths = RuntimePathManager(context, RootfsValidator(ElfInspector()))
        val root = paths.workspaceDir.resolve("real-project").apply { mkdirs() }
        val original = root.resolve("源文件/ 说明 .txt").apply {
            parentFile!!.mkdirs()
            writeText("原文")
        }
        val entity = WorkspaceEntity("本地", root.path, 17L, ownsDirectory = false)
        val repo = TestRegistry(entity)
        private val manager = WorkspaceManager(paths, repo, ProjectTemplateEngine(context))
        val bridge = WorkspaceBridge(bus, WorkspaceAccess(manager, repo) { false }, this, dispatcher)
        var frame: Map<*, *> = emptyMap<Any, Any>()
        suspend fun connect() {
            lifecycle.currentState = Lifecycle.State.CREATED
            bus.receive(EVENT, "listen", mapOf("v" to 1))
            assertTrue(bus.frames.tryReceive().isFailure)
            lifecycle.currentState = Lifecycle.State.STARTED
            update()
        }
        suspend fun update() = updateFrom(bus.frames.receive())
        fun updateFrom(raw: Any?) { frame = raw as Map<*, *> }
        fun request() = mapOf("v" to 1, "revision" to frame["revision"], "session" to frame["session"])
        fun projectId() = frame.rows("projects").single()["id"] as String
        suspend fun call(method: String, vararg args: Pair<String, Any?>) =
            updateFrom(bus.receive(METHOD, method, request() + args.toMap()))
        suspend fun error(method: String, args: Map<String, Any?>): String? = try {
            bus.receive(METHOD, method, args)
            null
        } catch (failure: FlutterException) {
            assertNull(failure.details)
            failure.code
        }
        suspend fun select() = call("select", "projectId" to projectId())
        suspend fun open(name: String) =
            call("open", "entryId" to frame.rows("entries").single { it["name"] == name }["id"])
        suspend fun save(text: String) = call("save", "previewId" to frame.preview()["id"], "text" to text)
        suspend fun edit() {
            connect()
            select()
            open("源文件")
            open(" 说明 .txt")
        }
    }

    private class TestRegistry(initial: WorkspaceEntity) : WorkspaceRepository {
        val rows = MutableStateFlow(listOf(initial))
        @Volatile var pause: CompletableDeferred<Unit>? = null
        val entered = CompletableDeferred<Unit>()
        override fun observeAll() = rows
        override suspend fun listAll() = rows.value
        override suspend fun findByName(name: String): WorkspaceEntity? {
            pause?.let { entered.complete(Unit); it.await() }
            return rows.value.firstOrNull { it.name == name }
        }
        override suspend fun upsert(workspace: WorkspaceEntity): Unit = error("unexpected registration")
        override suspend fun delete(name: String): Unit = error("unexpected removal")
    }

    private class Bus : BinaryMessenger {
        val handlers = mutableMapOf<String, BinaryMessenger.BinaryMessageHandler>()
        val frames = Channel<Map<*, *>>(Channel.UNLIMITED)
        private val codec = StandardMethodCodec.INSTANCE
        override fun setMessageHandler(channel: String, handler: BinaryMessenger.BinaryMessageHandler?) {
            if (handler == null) handlers.remove(channel) else handlers[channel] = handler
        }
        override fun send(channel: String, message: ByteBuffer?) {
            check(channel == EVENT)
            if (message != null) frames.trySend(codec.decodeEnvelope(message.apply { flip() }) as Map<*, *>).getOrThrow()
        }
        override fun send(channel: String, message: ByteBuffer?, callback: BinaryMessenger.BinaryReply?) =
            send(channel, message)
        suspend fun receive(channel: String, method: String, args: Any?): Any? {
            val deferred = CompletableDeferred<ByteBuffer?>()
            val wire = codec.encodeMethodCall(MethodCall(method, args))
            handlers.getValue(channel).onMessage(wire.apply { flip() }) {
                check(deferred.complete(it)) { "MethodChannel replied twice" }
            }
            return codec.decodeEnvelope(checkNotNull(deferred.await()).apply { flip() })
        }
    }

    private companion object {
        const val METHOD = "top.wkbin.tianxuan.front/workspace"
        const val EVENT = "$METHOD-events"
        fun Map<*, *>.rows(key: String) = (get(key) as List<*>).map { it as Map<*, *> }
        fun Map<*, *>.preview() = get("preview") as Map<*, *>
    }
}
