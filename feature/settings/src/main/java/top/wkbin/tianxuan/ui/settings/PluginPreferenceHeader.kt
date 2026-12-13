package top.wkbin.tianxuan.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import top.wkbin.tianxuan.core.model.AgentPlugin
import top.wkbin.tianxuan.feature.settings.R
import top.wkbin.tianxuan.ui.components.SectionHeader

/** allPlugins is a DataStore preference snapshot, not a stream of runtime health checks. */
@Composable
internal fun PluginPreferenceHeader(plugins: List<AgentPlugin>) {
    SectionHeader(
        title = if (plugins.isEmpty()) stringResource(R.string.plugin_preferences_title) else
            stringResource(R.string.plugin_preferences_count, plugins.count { it.isEnabled }, plugins.size),
        subtitle = stringResource(R.string.plugin_preferences_scope),
    )
}
