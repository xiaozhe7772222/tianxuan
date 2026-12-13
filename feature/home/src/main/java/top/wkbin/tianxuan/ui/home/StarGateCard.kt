package top.wkbin.tianxuan.ui.home

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import top.wkbin.tianxuan.core.common.astronomy.BeiDou
import top.wkbin.tianxuan.feature.home.R
import top.wkbin.tianxuan.ui.components.MainDestination
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTextButton
import top.wkbin.tianxuan.ui.components.TianXuanDipperMark

// Art-directed only inside the illustration. Navigation and live statuses keep the user's palette.
private val Ink = Color(0xFF05151F)
private val Paper = Color(0xFFFFF7E9)
private val Moon = Color(0xFFF4D8A5)

/** Chat and projects never require a disclosure, and opening either preserves the existing stack. */
@Composable
internal fun StarGateCard(
    terminalReady: Boolean,
    onNavigate: (MainDestination) -> Unit,
    onOpenTerminal: () -> Unit,
    onOpenStarGate: ((String) -> Unit)?,
) {
    val open: (BeiDou) -> Unit = { star ->
        if (star != BeiDou.TIAN_JI || terminalReady) {
            if (onOpenStarGate != null) {
                onOpenStarGate(star.gateKey)
            } else {
                when (star) {
                    BeiDou.TIAN_SHU -> onNavigate(MainDestination.Agent)
                    BeiDou.TIAN_XUAN -> onNavigate(MainDestination.Workspace)
                    BeiDou.TIAN_JI -> onOpenTerminal()
                    BeiDou.YAO_GUANG -> onNavigate(MainDestination.Settings)
                    else -> Unit // Never offered without the extended host.
                }
            }
        }
    }

    RuntimeCard(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(22.dp),
        contentPadding = PaddingValues(0.dp),
    ) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val effectiveWidth = maxWidth / LocalDensity.current.fontScale.coerceAtLeast(1f)
            val wide = effectiveWidth >= 540.dp
            val inset = if (wide) 28.dp else 16.dp
            Box(Modifier.fillMaxWidth().heightIn(min = if (wide) 218.dp else 176.dp)) {
                NightHorizon(Modifier.matchParentSize(), dimForText = effectiveWidth < 246.dp)
                Column(
                    Modifier.align(Alignment.CenterStart).fillMaxWidth()
                        .padding(horizontal = inset, vertical = if (wide) 24.dp else 18.dp),
                ) {
                    // Same seven points as the chat welcome. The artwork itself carries no text.
                    val palette = MaterialTheme.colorScheme
                    MaterialTheme(colorScheme = palette.copy(primary = Moon, tertiary = Paper)) {
                        TianXuanDipperMark(
                            modifier = Modifier.size(if (wide) 88.dp else 66.dp, if (wide) 40.dp else 30.dp),
                            highlightedGate = BeiDou.TIAN_XUAN.gateKey,
                        )
                    }
                    Spacer(Modifier.height(5.dp))
                    Text(
                        text = stringResource(if (onOpenStarGate != null) R.string.home_dipper_title else R.string.home_dipper_shortcuts),
                        modifier = Modifier.semantics { heading() },
                        color = Paper,
                        fontFamily = FontFamily.Serif,
                        style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.Medium,
                        fontSize = if (wide) 34.sp else 26.sp,
                        lineHeight = if (wide) 44.sp else 34.sp,
                        letterSpacing = 1.sp,
                    )
                    Spacer(Modifier.height(if (wide) 24.dp else 18.dp))
                    PrimaryGates(open)
                }
            }
        }
        ToolShelf(terminalReady = terminalReady, fullChart = onOpenStarGate != null, open = open)
    }
}

@Composable
private fun NightHorizon(modifier: Modifier, dimForText: Boolean) {
    // The moon is at (83%, 27%). Preserve it in landscape, and keep the art at the top when
    // accessibility text makes the hero much taller. Cap its height on narrow, large-type
    // layouts so the moon stays above the headline. Solid ink continues below the artwork.
    Box(modifier.drawWithCache { onDrawBehind { drawRect(Ink) } }, contentAlignment = Alignment.TopEnd) {
        Image(
            painter = painterResource(R.drawable.home_tianxuan_horizon),
            contentDescription = null,
            contentScale = ContentScale.Crop,
            alignment = BiasAlignment(horizontalBias = 0.85f, verticalBias = -0.58f),
            modifier = Modifier.widthIn(max = 760.dp).heightIn(max = if (dimForText) 150.dp else 252.dp).fillMaxSize().drawWithCache {
                val left = Brush.horizontalGradient(
                    0f to Ink, 0.28f to Ink.copy(alpha = 0.68f), 0.62f to Ink.copy(alpha = 0.05f), 1f to Color.Transparent,
                )
                val bottom = Brush.verticalGradient(0.75f to Color.Transparent, 1f to Ink)
                onDrawWithContent {
                    drawContent()
                    drawRect(left)
                    drawRect(bottom)
                    if (dimForText) drawRect(Ink.copy(alpha = 0.65f))
                }
            },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PrimaryGates(open: (BeiDou) -> Unit) {
    // Measure the localized button labels: narrow English and 200% font should wrap as units.
    FlowRow(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        HeroAction(RuntimeIconName.Chat, R.string.home_gate_agent, primary = true) { open(BeiDou.TIAN_SHU) }
        HeroAction(RuntimeIconName.FolderOpen, R.string.home_gate_workspace, primary = false) { open(BeiDou.TIAN_XUAN) }
    }
}

@Composable
private fun HeroAction(icon: RuntimeIconName, label: Int, primary: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(15.dp)
    val ink = if (primary) Ink else Paper
    val alias = stringResource(if (primary) MainDestination.Agent.labelRes else MainDestination.Workspace.labelRes)
    val action = stringResource(R.string.home_gate_star_action, stringResource(label), alias)
    // RuntimeButton's glass row is exactly 48dp tall. An opaque, content-sized inner Surface
    // instead protects contrast on the illustration while the shared button owns touch + focus.
    RuntimeTextButton(
        onClick = onClick,
        modifier = Modifier.heightIn(min = 48.dp).semantics {
            role = Role.Button
            this.onClick(label = action, action = null)
        },
        shape = shape,
        contentPadding = PaddingValues(0.dp),
        colors = ButtonDefaults.textButtonColors(contentColor = ink),
    ) {
        Surface(
            shape = shape,
            color = if (primary) Moon else Color(0xFF122E39),
            contentColor = ink,
            border = if (primary) null else BorderStroke(1.dp, Paper.copy(alpha = 0.42f)),
        ) {
            Row(
                modifier = Modifier.heightIn(min = 48.dp).padding(horizontal = 13.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                RuntimeIcon(icon, Modifier.size(18.dp), tint = ink)
                Text(
                    text = stringResource(label),
                    style = MaterialTheme.typography.labelLarge,
                    color = ink,
                    fontWeight = if (primary) FontWeight.Bold else FontWeight.Medium,
                )
            }
        }
    }
}
