package top.wkbin.tianxuan.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.feature.settings.R
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.TianXuanBrandBadge

/** The installed package, not a guessed channel based on a display version, identifies Workbench. */
@Composable
internal fun aboutBuildLabel(versionName: String, workbench: Boolean): String {
    val known = versionName.isNotBlank() && versionName != "unknown"
    val version = if (known) "v" + versionName.removePrefix("v")
        else stringResource(R.string.settings_about_unknown_version)
    return if (workbench) {
        stringResource(R.string.settings_about_workbench, version.removeSuffix("-workbench"))
    } else version
}

@Composable
internal fun AboutBrandCard(version: String, workbench: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        containerColor = colors.surfaceContainerHigh,
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
        onClick = onClick,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            TianXuanBrandBadge(52.dp)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    text = stringResource(R.string.settings_legacy_0105),
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = aboutBuildLabel(version, workbench),
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.onSurfaceVariant,
                )
            }
            RuntimeIcon(RuntimeIconName.ChevronRight, Modifier.size(16.dp), colors.onSurfaceVariant)
        }
    }
}
