// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import top.wkbin.tianxuan.service.AgentNoticeDelivery
import top.wkbin.tianxuan.service.AgentNoticeDelivery.Problem

@Composable
internal fun agentNoticeWarningText(): String? =
    when (AgentNoticeDelivery.problem.collectAsStateWithLifecycle().value) {
        Problem.DISABLED -> stringResource(R.string.tianxuan_agent_notices_off)
        Problem.FAILED -> stringResource(R.string.tianxuan_agent_notices_failed)
        Problem.TIMED_OUT -> stringResource(R.string.tianxuan_agent_notices_expired)
        null -> null
    }
