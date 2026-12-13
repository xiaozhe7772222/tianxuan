package top.wkbin.tianxuan.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import top.wkbin.tianxuan.feature.settings.R
import top.wkbin.tianxuan.ui.components.RuntimeIconName

@Composable
internal fun WorkbenchUpdatesRow(onOpenReleases: () -> Unit) {
    SettingsRow(
        wrapText = true,
        icon = RuntimeIconName.Github,
        title = stringResource(R.string.settings_update_releases),
        subtitle = stringResource(R.string.settings_workbench_release_channel),
        onClick = onOpenReleases,
    )
}
