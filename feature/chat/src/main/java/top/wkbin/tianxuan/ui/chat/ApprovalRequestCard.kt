package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import top.wkbin.tianxuan.core.database.AgentApprovalRequestEntity
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.harness.approval.SessionApprovalGrants
import top.wkbin.tianxuan.ui.components.RuntimeButton as Button
import top.wkbin.tianxuan.ui.components.RuntimeCheckbox as Checkbox
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeOutlinedButton as OutlinedButton

@Composable
internal fun ApprovalRequestCard(
    request: AgentApprovalRequestEntity,
    onApprove: (rememberForSession: Boolean) -> Unit,
    onReject: () -> Unit,
) {
    val riskColor = when (request.riskLevel) {
        "critical" -> MaterialTheme.colorScheme.error
        "high" -> Color(0xFFB45309)
        else -> MaterialTheme.colorScheme.primary
    }
    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shape = RoundedCornerShape(12.dp),
        border = androidx.compose.foundation.BorderStroke(1.dp, riskColor.copy(alpha = 0.55f)),
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                RuntimeIcon(RuntimeIconName.Shield, Modifier.size(18.dp), riskColor)
                Text(stringResource(R.string.chat_approval_required), style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Bold))
                Surface(color = riskColor.copy(alpha = 0.12f), shape = RoundedCornerShape(4.dp)) {
                    Text(
                        request.riskLevel.uppercase(),
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                        style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Bold),
                        color = riskColor,
                    )
                }
            }
            Text(request.summary, style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace))
            Text(request.reason, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

            // 同一个列表位置会先后展示多张卡。不能把前一张的勾选或提交状态沿用到下一张。
            var rememberForSession by remember(request) { mutableStateOf(false) }
            var resolving by remember(request) { mutableStateOf(false) }
            var now by remember(request) { mutableStateOf(System.currentTimeMillis()) }
            LaunchedEffect(request) {
                while (request.expiresAt != Long.MAX_VALUE && request.expiresAt > now) {
                    delay(minOf(15_000L, request.expiresAt - now))
                    now = System.currentTimeMillis()
                }
            }
            val expired = request.expiresAt <= now
            val canRemember = SessionApprovalGrants.canRemember(request)
            val canAnswer = !expired && !resolving && request.status == AgentApprovalRequestEntity.STATUS_PENDING
            if (expired) {
                Text(
                    stringResource(R.string.chat_approval_expired),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.error,
                )
            } else if (request.expiresAt != Long.MAX_VALUE) {
                val minutes = (request.expiresAt - now - 1) / 60_000L + 1
                Text(
                    if (minutes == 1L) {
                        stringResource(R.string.chat_approval_expires_soon)
                    } else {
                        stringResource(R.string.chat_approval_expires_minutes, minutes)
                    },
                    style = MaterialTheme.typography.labelSmall,
                    color = if (minutes <= 2) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            if (!expired && canRemember) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .toggleable(
                            value = rememberForSession,
                            enabled = canAnswer,
                            role = Role.Checkbox,
                            onValueChange = { rememberForSession = it },
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Checkbox(checked = rememberForSession, onCheckedChange = null, enabled = canAnswer)
                    Text(
                        stringResource(R.string.chat_approval_remember_session),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else if (!expired) {
                Text(
                    stringResource(R.string.chat_approval_once),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            fun answer(approved: Boolean) {
                // 同帧连点、后台唤醒或倒计时尚未刷新时也不能重发或提交过期审批。
                if (!canAnswer || resolving) return
                now = System.currentTimeMillis()
                if (request.expiresAt <= now) return
                resolving = true
                if (approved) onApprove(canRemember && rememberForSession) else onReject()
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedButton(
                    onClick = { answer(false) },
                    enabled = canAnswer,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.chat_reject)) }
                Button(
                    onClick = { answer(true) },
                    enabled = canAnswer,
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.chat_approve_continue)) }
            }
        }
    }
}
