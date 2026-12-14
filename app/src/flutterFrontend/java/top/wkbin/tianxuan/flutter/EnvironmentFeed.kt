package top.wkbin.tianxuan.flutter

import android.app.NotificationManager
import android.content.Context
import android.os.PowerManager
import android.provider.Settings
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onStart
import top.wkbin.tianxuan.core.datastore.RuntimePreferences
import top.wkbin.tianxuan.core.model.InstalledDistro
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.runtime.DistributionCatalog
import top.wkbin.tianxuan.runtime.LinuxRuntime

/** No SettingsViewModel initialization or OS permission launcher. A failed check is unknown. */
internal class EnvironmentFeed(
    private val context: Context,
    runtime: LinuxRuntime,
    preferences: RuntimePreferences,
) {
    private val permissions = MutableStateFlow(AccessReading())
    private val mode = preferences.effectiveExecutionMode
        .map<_, String?> { it.id }.onStart { emit(null) }.catch { emit(null) }

    val events: Flow<Map<String, Any?>> = combine(
        runtime.state, runtime.installedDistros, runtime.activeDistroId, mode, permissions,
    ) { phase, distros, active, effective, access ->
        environmentEvent(phase, distros, active, effective, access)
    }.distinctUntilChanged()

    fun refreshPermissions() {
        permissions.value = AccessReading(
            notifications = runCatching {
                context.getSystemService(NotificationManager::class.java)?.areNotificationsEnabled()
            }.getOrNull(),
            overlay = runCatching { Settings.canDrawOverlays(context) }.getOrNull(),
            batteryExempt = runCatching {
                context.getSystemService(PowerManager::class.java)
                    ?.isIgnoringBatteryOptimizations(context.packageName)
            }.getOrNull(),
        )
    }
}

internal data class AccessReading(
    val notifications: Boolean? = null,
    val overlay: Boolean? = null,
    val batteryExempt: Boolean? = null,
)

internal fun environmentEvent(
    phase: RuntimeState,
    distros: List<InstalledDistro>,
    active: String,
    effective: String?,
    access: AccessReading,
): Map<String, Any?> {
    val transfer = (phase as? RuntimeState.Initializing)?.transfer
    return mapOf(
        "v" to 1,
        "kind" to "environment",
        "phase" to when (phase) {
            RuntimeState.NotInitialized -> "idle"
            is RuntimeState.Initializing -> "initializing"
            RuntimeState.Ready -> "ready"
            is RuntimeState.Error -> "error"
        },
        "mode" to effective?.takeIf { it in setOf("PROOT", "ROOT", "SHIZUKU") },
        "downloadPercent" to transfer?.percent,
        "distros" to distros.map { distro ->
            val known = DistributionCatalog.supported.firstOrNull { it.id.equals(distro.id, true) }
            mapOf(
                "name" to (known?.displayName ?: "其他发行版"),
                "manager" to distro.packageManager.takeIf { it in setOf("apk", "apt", "dnf", "zypper", "pacman") },
                "bytes" to distro.sizeBytes.takeIf { it > 0L },
                "active" to (distro.id.isNotBlank() && distro.id.equals(active, true)),
            )
        },
        "notifications" to access.notifications,
        "overlay" to access.overlay,
        "batteryExempt" to access.batteryExempt,
    )
}
