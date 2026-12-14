package top.wkbin.tianxuan.flutter

import android.app.ActivityManager
import android.content.Intent
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import org.koin.android.ext.android.getKoin
import top.wkbin.tianxuan.MainActivity
import top.wkbin.tianxuan.runtime.WorkspaceManager

class TianXuanFlutterActivity : FlutterActivity() {
    private var desktopChannel: MethodChannel? = null
    private val bridgeHandles = ArrayDeque<AutoCloseable>()

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val koin = getKoin()
        val workspace = WorkspaceBridge.attach(flutterEngine, koin.get<WorkspaceManager>(), koin.get(), this)
        bridgeHandles.addLast(workspace)
        bridgeHandles.addLast(ChatBridge.attach(flutterEngine, this, koin))
        bridgeHandles.addLast(GitBridge.attach(flutterEngine, workspace, koin.get(), this))
        bridgeHandles.addLast(LocalTerminalBridge.attach(flutterEngine, workspace, koin.get(), this))
        bridgeHandles.addLast(BrowserBridge.attach(flutterEngine, koin.get(), koin.get(), koin.get(), this))
        desktopChannel = MethodChannel(
            flutterEngine.dartExecutor.binaryMessenger,
            "top.wkbin.tianxuan.front/host",
        ).apply {
            setMethodCallHandler { call, result ->
                when (call.method) {
                    "status" -> {
                        val memory = ActivityManager.MemoryInfo()
                        (getSystemService(ACTIVITY_SERVICE) as ActivityManager).getMemoryInfo(memory)
                        result.success(mapOf(
                            "packageId" to packageName,
                            "availableMemoryBytes" to memory.availMem,
                            "lowMemory" to memory.lowMemory,
                        ))
                    }
                    "openNativeWorkbench" -> {
                        startActivity(Intent(this@TianXuanFlutterActivity, MainActivity::class.java))
                        result.success(null)
                    }
                    else -> result.notImplemented()
                }
            }
        }
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        desktopChannel?.setMethodCallHandler(null)
        desktopChannel = null
        while (bridgeHandles.isNotEmpty()) bridgeHandles.removeLast().close()
        super.cleanUpFlutterEngine(flutterEngine)
    }
}
