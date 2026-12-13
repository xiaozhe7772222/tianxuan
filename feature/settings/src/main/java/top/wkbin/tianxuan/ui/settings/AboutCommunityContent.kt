package top.wkbin.tianxuan.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.model.Community
import top.wkbin.tianxuan.feature.settings.R
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTopBar

@Composable
internal fun AboutCommunityContent(
    version: String,
    workbenchPreview: Boolean,
    checking: Boolean,
    autoCheckUpdates: Boolean,
    onBack: () -> Unit,
    onOpenAbout: () -> Unit,
    onOpenSponsor: () -> Unit,
    onOpenNotes: () -> Unit,
    onOpenReleases: () -> Unit,
    onCheckUpdates: () -> Unit,
    onAutoCheckChange: (Boolean) -> Unit,
    onReplayGuides: () -> Unit,
) {
    val context = LocalContext.current
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                // Reserve room for Back and fit the full English heading at the current font scale.
                val compact = maxWidth < 72.dp + 164.dp * LocalDensity.current.fontScale
                val title = if (compact) R.string.settings_about_short_title else R.string.settings_legacy_0104
                RuntimeTopBar(stringResource(title), onBack)
            }
        },
    ) { padding ->
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding)
                .wrapContentWidth().widthIn(max = 720.dp),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            item { AboutBrandCard(version, workbenchPreview, onOpenAbout) }
            item {
                Text(
                    text = stringResource(R.string.settings_legacy_0107),
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 4.dp, bottom = 4.dp),
                )
                SettingsGroup {
                    if (workbenchPreview) {
                        WorkbenchUpdatesRow(onOpenReleases)
                    } else {
                        SettingsRow(
                            wrapText = true,
                            icon = RuntimeIconName.Update,
                            title = stringResource(R.string.settings_legacy_0108),
                            subtitle = stringResource(R.string.settings_about_update_source),
                            value = if (checking) stringResource(R.string.settings_legacy_0109) else null,
                            onClick = if (checking) null else onCheckUpdates,
                        )
                    }
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                    SettingsRow(
                        wrapText = true,
                        icon = RuntimeIconName.Document,
                        title = stringResource(R.string.settings_about_notes),
                        subtitle = stringResource(
                            if (workbenchPreview) R.string.settings_about_preview_notes
                            else R.string.settings_about_release_notes,
                        ),
                        onClick = onOpenNotes,
                    )
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                    if (!workbenchPreview) {
                        ToggleRow(
                            icon = RuntimeIconName.Update,
                            title = stringResource(R.string.settings_legacy_0112),
                            subtitle = stringResource(R.string.settings_legacy_0113),
                            checked = autoCheckUpdates,
                            change = onAutoCheckChange,
                        )
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                    }
                    SettingsRow(
                        wrapText = true,
                        icon = RuntimeIconName.Sparkles,
                        title = stringResource(R.string.settings_about_guides),
                        subtitle = stringResource(R.string.settings_about_guides_description),
                        onClick = onReplayGuides,
                    )
                }
            }

            item {
                Text(
                    text = stringResource(R.string.settings_legacy_0114),
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 4.dp, bottom = 4.dp),
                )
                SettingsGroup {
                    SettingsRow(
                        wrapText = true,
                        icon = RuntimeIconName.Github,
                        title = stringResource(R.string.settings_about_github),
                        subtitle = REPO_URL,
                        onClick = { openBrowser(context, REPO_URL) },
                    )
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                    SettingsRow(
                        wrapText = true,
                        icon = RuntimeIconName.Qq,
                        title = stringResource(R.string.settings_legacy_0117),
                        subtitle = stringResource(R.string.settings_dynamic_qq_group, Community.QQ_GROUP_ID),
                        onClick = { joinQqGroup(context) },
                    )
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                    SettingsRow(
                        wrapText = true,
                        icon = RuntimeIconName.Sponsor,
                        title = stringResource(R.string.settings_about_sponsor),
                        subtitle = stringResource(R.string.settings_about_sponsor_description),
                        onClick = onOpenSponsor,
                    )
                }
            }
        }
    }
}
