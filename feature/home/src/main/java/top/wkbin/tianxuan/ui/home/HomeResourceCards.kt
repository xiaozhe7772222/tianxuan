package top.wkbin.tianxuan.ui.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.feature.home.R
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeLinearProgressIndicator

/** StatFs measures the containing volume, not a health check or a sandbox quota. */
@Composable
internal fun HomeResourceCards(metrics: SystemResourceMetrics) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        if (maxWidth / LocalDensity.current.fontScale.coerceAtLeast(1f) < 320.dp) {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                MemoryCard(metrics, Modifier.fillMaxWidth())
                StorageCard(metrics, Modifier.fillMaxWidth())
            }
        } else {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                MemoryCard(metrics, Modifier.weight(1f))
                StorageCard(metrics, Modifier.weight(1f))
            }
        }
    }
}

@Composable
private fun MemoryCard(metrics: SystemResourceMetrics, modifier: Modifier) {
    ResourceMetricCard(
        modifier = modifier,
        title = stringResource(R.string.home_memory),
        primaryValue = stringResource(R.string.home_memory_value, metrics.memoryUsedMb),
        secondaryValue = stringResource(R.string.home_memory_total, metrics.memoryTotalMb),
        progress = if (metrics.memoryTotalMb > 0) metrics.memoryUsagePercent.coerceIn(0, 100) else null,
        progressText = stringResource(R.string.home_memory_used, metrics.memoryUsagePercent),
        extraInfo = stringResource(R.string.home_app_heap, metrics.appHeapUsedMb),
        accentColor = MaterialTheme.colorScheme.primary,
        icon = RuntimeIconName.Cpu,
    )
}

@Composable
private fun StorageCard(metrics: SystemResourceMetrics, modifier: Modifier) {
    val free = (metrics.storageTotalGb - metrics.storageUsedGb).coerceAtLeast(0.0)
    val space = stringResource(R.string.home_storage_free, free)
    ResourceMetricCard(
        modifier = modifier,
        title = stringResource(R.string.home_storage),
        primaryValue = stringResource(R.string.home_storage_value, metrics.storageUsedGb),
        secondaryValue = stringResource(R.string.home_storage_total, metrics.storageTotalGb),
        progress = if (metrics.storageTotalGb > 0) metrics.storageUsagePercent.coerceIn(0, 100) else null,
        progressText = stringResource(R.string.home_storage_used, metrics.storageUsagePercent),
        extraInfo = if (metrics.storageUsagePercent >= 90) stringResource(R.string.home_cleanup_recommended, space) else space,
        accentColor = MaterialTheme.colorScheme.secondary,
        icon = RuntimeIconName.Storage,
    )
}

@Composable
private fun ResourceMetricCard(
    modifier: Modifier,
    title: String,
    primaryValue: String,
    secondaryValue: String,
    progress: Int?,
    progressText: String,
    extraInfo: String,
    accentColor: Color,
    icon: RuntimeIconName,
) {
    val colors = MaterialTheme.colorScheme
    val accent = when {
        progress == null -> colors.outline
        progress >= 90 -> colors.error
        progress >= 80 -> colors.tertiary
        else -> accentColor
    }
    RuntimeCard(modifier = modifier, contentPadding = PaddingValues(14.dp)) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = title,
                    modifier = Modifier.weight(1f),
                    style = MaterialTheme.typography.labelMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                RuntimeIcon(icon, Modifier.size(16.dp), tint = accent)
            }
            if (progress == null) {
                Text(stringResource(R.string.home_metric_missing), style = MaterialTheme.typography.bodySmall)
                return@Column
            }
            Text(
                text = primaryValue,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                color = colors.onSurface,
            )
            RuntimeLinearProgressIndicator(
                progress = { progress / 100f },
                modifier = Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(4.dp)),
                color = accent,
                trackColor = colors.surfaceContainerHighest,
            )
            Text(
                text = "$progressText · $secondaryValue",
                style = MaterialTheme.typography.labelSmall,
                color = if (progress >= 80) accent else colors.onSurfaceVariant,
            )
            Text(extraInfo, style = MaterialTheme.typography.labelSmall, color = colors.onSurfaceVariant)
        }
    }
}
