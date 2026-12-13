package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import top.wkbin.tianxuan.core.common.astronomy.BeiDou
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.ui.components.TianXuanDipperMark

private val Ink = Color(0xFF061621)
private val Jade = Color(0xFF16434A)
private val Moonlight = Color(0xFFF4DCAC)
private val Paper = Color(0xFFFFF9EE)
private val Celadon = Color(0xFFAFD4CE)
private val Night = Brush.horizontalGradient(listOf(Ink, Color(0xFF0B2732), Jade))

/** A static, decorative astrolabe. No artificial "online" indicators or spinning process animation. */
@Composable
internal fun SessionSky() {
    BoxWithConstraints(
        Modifier.fillMaxWidth().drawBehind { drawRect(Night) },
    ) {
        val scale = LocalDensity.current.fontScale
        val showChart = maxWidth >= 292.dp && scale <= 1.3f
        val chart = if (maxWidth >= 400.dp) 142.dp else 104.dp
        if (showChart) {
            StarDial(Modifier.align(Alignment.CenterEnd).padding(end = 10.dp).size(chart))
        }
        Column(
            Modifier.fillMaxWidth().heightIn(min = 116.dp)
                .padding(start = 18.dp, end = if (showChart) chart + 12.dp else 18.dp, top = 16.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(5.dp, Alignment.CenterVertically),
        ) {
            Text(
                stringResource(R.string.chat_start_brand),
                color = Moonlight,
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 1.sp,
            )
            Text(
                stringResource(R.string.chat_start_question),
                style = MaterialTheme.typography.headlineSmall,
                color = Paper,
                fontWeight = FontWeight.Medium,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                stringResource(R.string.chat_agent_intro),
                style = MaterialTheme.typography.bodySmall,
                color = Celadon,
            )
        }
    }
}

@Composable
private fun StarDial(modifier: Modifier) {
    Box(modifier, contentAlignment = Alignment.Center) {
        Canvas(Modifier.matchParentSize()) {
            val radius = size.minDimension * 0.43f
            val line = 0.8.dp.toPx()
            drawCircle(Celadon.copy(alpha = 0.18f), radius, style = Stroke(line))
            drawCircle(Celadon.copy(alpha = 0.30f), radius * 0.87f, style = Stroke(line))
            repeat(48) { tick ->
                val major = tick % 4 == 0
                rotate(tick * 7.5f) {
                    drawLine(
                        if (major) Moonlight.copy(alpha = 0.8f) else Celadon.copy(alpha = 0.40f),
                        center - Offset(0f, radius),
                        center - Offset(0f, radius * if (major) 0.90f else 0.96f),
                        strokeWidth = line,
                    )
                }
            }
            rotate(37.5f) {
                drawCircle(Moonlight, 2.4.dp.toPx(), center - Offset(0f, radius))
            }
        }
        MaterialTheme(colorScheme = MaterialTheme.colorScheme.copy(primary = Paper, tertiary = Moonlight)) {
            TianXuanDipperMark(
                Modifier.fillMaxWidth(0.72f),
                highlightedGate = BeiDou.TIAN_SHU.gateKey,
            )
        }
    }
}
