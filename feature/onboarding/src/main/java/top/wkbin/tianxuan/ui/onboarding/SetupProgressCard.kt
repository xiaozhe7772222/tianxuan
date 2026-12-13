package top.wkbin.tianxuan.ui.onboarding

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.core.model.TransferPhase
import top.wkbin.tianxuan.feature.onboarding.R
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeLinearProgressIndicator

internal fun rootfsArchiveMimeTypes() = arrayOf(
    "application/gzip", "application/x-gzip", "application/x-tar", "application/x-xz",
    "application/zstd", "application/x-zstd", "application/x-compressed-tar", "application/octet-stream",
)

/** Only measured image bytes are determinate here, never the whole setup's weighted estimate. */
@Composable
internal fun SetupProgressCard(state: RuntimeState.Initializing) {
    val transfer = state.transfer
    val fraction = transfer?.fraction
    val title = setupStageTitle(state)
    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        borderColor = MaterialTheme.colorScheme.outlineVariant,
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    title,
                    modifier = Modifier.weight(1f),
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                )
                transfer?.percent?.let { value ->
                    Text(
                        "$value%",
                        style = MaterialTheme.typography.labelMedium,
                        fontFamily = FontFamily.Monospace,
                        color = MaterialTheme.colorScheme.primary,
                        softWrap = false,
                    )
                }
            }
            RuntimeLinearProgressIndicator(
                progress = fraction?.let { value -> { value } },
                modifier = Modifier.fillMaxWidth().clearAndSetSemantics {
                    contentDescription = title
                    progressBarRangeInfo = fraction?.let { ProgressBarRangeInfo(it, 0f..1f) }
                        ?: ProgressBarRangeInfo.Indeterminate
                },
            )
            val detail = when {
                transfer?.phase == TransferPhase.DOWNLOADING && fraction == null ->
                    state.detail?.let { stringResource(R.string.setup_received, it) }
                state.step == "校验运行引擎" -> null
                else -> state.detail
            }
            detail?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun setupStageTitle(state: RuntimeState.Initializing): String {
    val transfer = state.transfer
    if (transfer != null) {
        val label = when (transfer.phase) {
            TransferPhase.CONNECTING -> R.string.setup_connecting
            TransferPhase.DOWNLOADING -> R.string.setup_downloading
            TransferPhase.EXTRACTING -> R.string.setup_extracting
        }
        return stringResource(label, transfer.distribution)
    }
    val label = when (state.step) {
        "detectArchitecture", "校验设备环境" -> R.string.setup_architecture
        "checkStorage" -> R.string.setup_storage
        "createDirectories" -> R.string.setup_directories
        "校验运行引擎" -> R.string.setup_engine
        "准备镜像" -> R.string.setup_prepare
        "configureRootfs", "配置 Linux 系统" -> R.string.setup_configure
        "configureDns" -> R.string.setup_dns
        "configureEnvironment" -> R.string.setup_environment
        "createWorkspace" -> R.string.setup_workspace
        "runHealthCheck" -> R.string.setup_health
        "导入 Linux RootFS" -> R.string.setup_import
        else -> return state.step
    }
    return stringResource(label)
}
