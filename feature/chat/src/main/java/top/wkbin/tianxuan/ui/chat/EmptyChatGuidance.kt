package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.model.QuickPhrase
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.runtime.WorkspaceProject
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

private const val VISIBLE_STARTERS = 3

/**
 * One item in the actual timeline. The available width here can be just the left
 * half of a split screen; using the screen width would put two unusable panes there.
 */
@Composable
internal fun EmptyChatGuidance(
    workspaceProject: WorkspaceProject?,
    onboardingPrivilege: OnboardingPrivilege?,
    quickPhrases: List<QuickPhrase>,
    onAddStarter: (String) -> Unit,
    onChooseModel: (() -> Unit)?,
) {
    val starters = remember(quickPhrases, workspaceProject?.projectType) {
        matchingStarters(quickPhrases, workspaceProject?.projectType)
    }
    var expanded by remember(workspaceProject?.linuxPath, workspaceProject?.projectType) { mutableStateOf(false) }
    val intro: @Composable () -> Unit = {
        ChatSessionIntro(workspaceProject?.name, onboardingPrivilege, onChooseModel)
    }
    val suggestions: @Composable () -> Unit = {
        StarterList(starters, expanded, onAddStarter) { expanded = !expanded }
    }
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        BoxWithConstraints(Modifier.widthIn(max = 960.dp).fillMaxWidth().padding(vertical = 10.dp)) {
            val twoColumns = starters.isNotEmpty() && maxWidth >= 680.dp && LocalDensity.current.fontScale <= 1.3f
            if (twoColumns) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                    Box(Modifier.weight(0.46f)) { intro() }
                    Box(Modifier.weight(0.54f)) { suggestions() }
                }
            } else {
                Column(
                    Modifier.align(Alignment.TopCenter).widthIn(max = 600.dp).fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    intro()
                    if (starters.isNotEmpty()) suggestions()
                }
            }
        }
    }
}

@Composable
private fun ChatSessionIntro(projectName: String?, privilege: OnboardingPrivilege?, onChooseModel: (() -> Unit)?) {
    val colors = MaterialTheme.colorScheme
    // A single continuous surface keeps small copy readable even over a custom glass wallpaper.
    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(22.dp),
        contentPadding = PaddingValues(0.dp),
    ) {
        SessionSky()
        if (!projectName.isNullOrBlank() || privilege != null || onChooseModel != null) {
            Surface(color = colors.surfaceContainerLow.copy(alpha = 0.96f)) {
                Column(
                    Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    if (!projectName.isNullOrBlank()) {
                        ChatDetail(RuntimeIconName.Folder, stringResource(R.string.chat_start_project, projectName), singleLine = true)
                    }
                    privilege?.let { ChatDetail(RuntimeIconName.Shield, stringResource(it.label)) }
                    if (onChooseModel != null) {
                        Row(
                            modifier = Modifier.fillMaxWidth()
                                .clickable(role = Role.Button, onClick = onChooseModel)
                                .heightIn(min = 48.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            RuntimeIcon(RuntimeIconName.Model, Modifier.size(17.dp), tint = colors.primary)
                            Text(
                                text = stringResource(R.string.chat_start_choose_model),
                                style = MaterialTheme.typography.labelLarge,
                                color = colors.onSurface,
                                modifier = Modifier.weight(1f),
                            )
                            RuntimeIcon(RuntimeIconName.ChevronRight, Modifier.size(18.dp), tint = colors.primary)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ChatDetail(icon: RuntimeIconName, label: String, singleLine: Boolean = false) {
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        RuntimeIcon(icon, Modifier.size(17.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(
            text = label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = if (singleLine) 1 else Int.MAX_VALUE,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun StarterList(
    starters: List<QuickPhrase>,
    expanded: Boolean,
    onAddStarter: (String) -> Unit,
    onToggle: () -> Unit,
) {
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    val colors = MaterialTheme.colorScheme
    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(22.dp),
        contentPadding = PaddingValues(0.dp),
        borderColor = colors.outlineVariant.copy(alpha = 0.6f),
    ) {
        Surface(color = colors.surface.copy(alpha = 0.96f)) {
            Column(Modifier.fillMaxWidth()) {
                Text(
                    text = stringResource(R.string.chat_quick_start),
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.onSurfaceVariant,
                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 2.dp)
                        .semantics { heading() },
                )
                val visible = if (expanded) starters else starters.take(VISIBLE_STARTERS)
                visible.forEachIndexed { index, phrase ->
                    key(phrase.id) {
                        if (index > 0) {
                            HorizontalDivider(
                                modifier = Modifier.padding(start = 48.dp, end = 16.dp),
                                color = colors.outlineVariant.copy(alpha = 0.55f),
                            )
                        }
                        val localized = remember(phrase, context, configuration) { phrase.localizedStarter(context) }
                        StarterRow(localized, onAddStarter)
                    }
                }
                if (starters.size > VISIBLE_STARTERS) {
                    RuntimeTextButton(
                        modifier = Modifier.align(Alignment.CenterHorizontally).heightIn(min = 48.dp),
                        onClick = onToggle,
                    ) {
                        Text(
                            if (expanded) stringResource(R.string.chat_start_less)
                            else stringResource(R.string.chat_start_more, starters.size - VISIBLE_STARTERS),
                            modifier = Modifier.weight(1f, fill = false),
                            color = colors.onSurface,
                        )
                        RuntimeIcon(
                            if (expanded) RuntimeIconName.ChevronUp else RuntimeIconName.ChevronDown,
                            Modifier.size(18.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun StarterRow(phrase: QuickPhrase, onAddStarter: (String) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val clickLabel = stringResource(R.string.chat_start_add_draft)
    Row(
        modifier = Modifier.fillMaxWidth().clickable(
            role = Role.Button,
            onClickLabel = clickLabel,
            onClick = { onAddStarter(phrase.content) },
        ).heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        RuntimeIcon(phrase.starterIcon(), Modifier.size(20.dp), tint = colors.primary)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                phrase.title.ifBlank { phrase.content },
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                color = colors.onSurface,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
            if (phrase.description.isNotBlank()) {
                Text(
                    phrase.description,
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        RuntimeIcon(RuntimeIconName.Plus, Modifier.size(18.dp), tint = colors.onSurfaceVariant)
    }
}
