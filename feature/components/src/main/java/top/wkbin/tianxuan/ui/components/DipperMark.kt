package top.wkbin.tianxuan.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.common.astronomy.BeiDou

// A schematic, not astronomical coordinates. Trace the bowl, close it, then follow the handle.
private val dipper = listOf(
    BeiDou.TIAN_SHU to Offset(9f, 18f),
    BeiDou.TIAN_XUAN to Offset(18f, 38f),
    BeiDou.TIAN_JI to Offset(41f, 33f),
    BeiDou.TIAN_QUAN to Offset(45f, 15f),
    BeiDou.YU_HENG to Offset(62f, 12f),
    BeiDou.KAI_YANG to Offset(76f, 9f),
    BeiDou.YAO_GUANG to Offset(93f, 17f),
)

/** Decorative mark. Labels and actions live in the surrounding UI, not the tiny stars. */
@Composable
fun TianXuanDipperMark(modifier: Modifier = Modifier, highlightedGate: String? = null) {
    val ink = MaterialTheme.colorScheme.primary
    val accent = MaterialTheme.colorScheme.tertiary
    Canvas(modifier.size(width = 104.dp, height = 48.dp)) {
        val unit = minOf(size.width / 104f, size.height / 48f)
        if (unit <= 0f) return@Canvas
        withTransform({
            translate((size.width - 104f * unit) / 2f, (size.height - 48f * unit) / 2f)
            scale(unit, unit, pivot = Offset.Zero)
        }) {
            val line = ink.copy(alpha = 0.58f)
            for (i in 1..dipper.lastIndex) {
                drawLine(line, dipper[i - 1].second, dipper[i].second, 1.3f, StrokeCap.Round)
            }
            drawLine(line, dipper[3].second, dipper.first().second, 1.3f, StrokeCap.Round)
            for ((gate, point) in dipper) {
                val selected = gate.gateKey == highlightedGate
                val color = if (selected) accent else ink
                drawCircle(color.copy(alpha = 0.14f), if (selected) 7f else 5f, point)
                drawCircle(color, if (selected) 3.4f else 2.3f, point)
                if (selected) {
                    drawCircle(color, 7f, point, style = Stroke(1f))
                }
            }
        }
    }
}
