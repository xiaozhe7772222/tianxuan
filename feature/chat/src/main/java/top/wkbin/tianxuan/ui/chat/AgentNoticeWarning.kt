// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** A delivery problem is not a task failure. The Android host supplies localized text. */
val LocalAgentNoticeWarning = compositionLocalOf<String?> { null }

@Composable
internal fun AgentNoticeWarning() {
    val warning = LocalAgentNoticeWarning.current ?: return
    Text(
        text = warning,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 2.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}
