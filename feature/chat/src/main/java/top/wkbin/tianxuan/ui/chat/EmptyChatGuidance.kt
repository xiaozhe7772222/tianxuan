package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.common.astronomy.BeiDou
import top.wkbin.tianxuan.core.model.QuickPhrase
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.runtime.WorkspaceProject
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTextButton
import top.wkbin.tianxuan.ui.components.TianXuanDipperMark

private const val VISIBLE_STARTERS = 3

/** A single item in the chat timeline; the existing LazyColumn handles small windows and IME. */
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
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    var expanded by remember(workspaceProject?.linuxPath, workspaceProject?.projectType) { mutableStateOf(false) }
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ChatHeading(workspaceProject?.name, onboardingPrivilege, onChooseModel)
            if (starters.isNotEmpty()) {
                Text(
                    text = stringResource(R.string.chat_quick_start),
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 4.dp, top = 4.dp),
                )
                val visible = if (expanded) starters else starters.take(VISIBLE_STARTERS)
                for (phrase in visible) {
                    key(phrase.id) {
                        val localized = remember(phrase, context, configuration) { phrase.localizedStarter(context) }
                        StarterRow(localized, onAddStarter)
                    }
                }
                if (starters.size > VISIBLE_STARTERS) {
                    RuntimeTextButton(
                        modifier = Modifier.align(Alignment.CenterHorizontally).heightIn(min = 48.dp),
                        onClick = { expanded = !expanded },
                    ) {
                        Text(
                            if (expanded) stringResource(R.string.chat_start_less)
                            else stringResource(R.string.chat_start_more, starters.size - VISIBLE_STARTERS),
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
private fun ChatHeading(
    projectName: String?,
    privilege: OnboardingPrivilege?,
    onChooseModel: (() -> Unit)?,
) {
    val colors = MaterialTheme.colorScheme
    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        containerColor = colors.surfaceContainerLow,
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    text = stringResource(R.string.chat_start_brand),
                    color = colors.primary,
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = stringResource(R.string.chat_agent_intro),
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.onSurface,
                    modifier = Modifier.semantics { heading() },
                )
            }
            TianXuanDipperMark(
                modifier = Modifier.size(width = 80.dp, height = 38.dp),
                highlightedGate = BeiDou.TIAN_SHU.gateKey,
            )
        }
        Text(
            text = stringResource(R.string.chat_start_hint),
            style = MaterialTheme.typography.bodyMedium,
            color = colors.onSurfaceVariant,
            modifier = Modifier.padding(top = 8.dp),
        )
        if (!projectName.isNullOrBlank()) {
            ChatDetail(RuntimeIconName.Folder, stringResource(R.string.chat_start_project, projectName), singleLine = true)
        }
        privilege?.let { ChatDetail(RuntimeIconName.Shield, stringResource(it.label)) }
        if (onChooseModel != null) {
            RuntimeTextButton(onClick = onChooseModel, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.chat_start_choose_model))
                RuntimeIcon(RuntimeIconName.ChevronRight, Modifier.size(18.dp))
            }
        }
    }
}

@Composable
private fun ChatDetail(icon: RuntimeIconName, label: String, singleLine: Boolean = false) {
    Row(
        Modifier.fillMaxWidth().padding(top = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        RuntimeIcon(icon, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.primary)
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
private fun StarterRow(phrase: QuickPhrase, onAddStarter: (String) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val clickLabel = stringResource(R.string.chat_start_add_draft)
    RuntimeCard(
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).semantics {
            role = Role.Button
            onClick(label = clickLabel, action = null)
        },
        borderColor = colors.outlineVariant,
        containerColor = colors.surface,
        onClick = { onAddStarter(phrase.content) },
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            RuntimeIcon(phrase.starterIcon(), Modifier.size(18.dp), tint = colors.primary)
            Column(Modifier.weight(1f)) {
                Text(
                    phrase.title.ifBlank { phrase.content },
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.onSurface,
                    maxLines = 1,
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
            RuntimeIcon(RuntimeIconName.Edit, Modifier.size(18.dp), tint = colors.onSurfaceVariant)
        }
    }
}
