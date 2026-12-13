package top.wkbin.tianxuan.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import top.wkbin.tianxuan.feature.settings.R
import top.wkbin.tianxuan.ui.components.RuntimeIconName

@Composable
internal fun WorkbenchUpdatesRow(versionName: String, onOpenReleases: () -> Unit) {
    SettingsRow(
        icon = RuntimeIconName.Github,
        title = stringResource(R.string.settings_update_releases),
        subtitle = stringResource(R.string.settings_workbench_release_channel),
        value = "v$versionName",
        onClick = onOpenReleases,
    )
}
