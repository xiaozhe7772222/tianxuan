package top.wkbin.tianxuan.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import top.wkbin.tianxuan.feature.components.R

/**
 * 天玄 · 宽屏常驻导航侧栏。
 *
 * 手机形态用底部栏（见 [RuntimeBottomBar]），平板横屏下换成常驻侧栏：
 * 拇指够不到底栏、键盘弹出后底栏被顶掉、且侧栏能一直显示当前门的位置——
 * 这三点是平板端的核心痛点。
 *
 * 宽度取自 [LocalConfiguration] 而非 Activity 的 windowMetrics：Compose 侧
 * 拿到的 configuration 已扣除系统栏，且在折叠/分屏时会随窗口变化重组，
 * 不需要额外注册监听。用 remember 缓存避免每次重组重复计算。
 */
@Composable
fun rememberWidthClass(): TianXuanWidthClass {
    val configuration = LocalConfiguration.current
    val widthDp = configuration.screenWidthDp
    // 屏幕宽度只在配置变化时才变，按它做 key 记住结果，避免无关重组重复判定
    return remember(widthDp) { widthClassOf(widthDp) }
}

/**
 * 常驻导航侧栏。
 *
 * @param selected 当前选中的门
 * @param onNavigate 点击导航
 * @param widthClass 宽度分型，由调用方决定（便于在测试中固定注入）
 * @param modifier 布局修饰
 */
@Composable
fun RuntimeNavRail(
    selected: MainDestination,
    onNavigate: (MainDestination) -> Unit,
    modifier: Modifier = Modifier,
    widthClass: TianXuanWidthClass = rememberWidthClass(),
) {
    val railWidth: Dp = if (widthClass.showsNavLabels) {
        TianXuanBreakpoints.RAIL_WIDTH_DP.dp
    } else {
        TianXuanBreakpoints.COMPACT_RAIL_WIDTH_DP.dp
    }

    Column(
        modifier = modifier
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical))
            .width(railWidth)
            .fillMaxHeight()
            .verticalScroll(rememberScrollState())
            .selectableGroup()
            .padding(vertical = 8.dp, horizontal = 8.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        MainDestination.entries.forEach { destination ->
            NavRailItem(
                destination = destination,
                selected = selected == destination,
                showLabel = widthClass.showsNavLabels,
                onClick = { onNavigate(destination) },
            )
        }
    }
}

/**
 * 单个导航项。
 *
 * 选中态用容器底色 + 文字加粗，而非只靠图标颜色变化：
 * 平板上导航项距拇指远，需要更明确的选中提示。
 */
@Composable
private fun NavRailItem(
    destination: MainDestination,
    selected: Boolean,
    showLabel: Boolean,
    onClick: () -> Unit,
) {
    val container = if (selected) {
        MaterialTheme.colorScheme.secondaryContainer
    } else {
        MaterialTheme.colorScheme.surface
    }
    val content = if (selected) {
        MaterialTheme.colorScheme.onSecondaryContainer
    } else {
        MaterialTheme.colorScheme.onSurfaceVariant
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .testTag(NAV_ITEM_TEST_TAG)
            .clip(MaterialTheme.shapes.large)
            .background(container)
            .navDescription(destination, compact = false)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .heightIn(min = 56.dp)
            .padding(vertical = 10.dp, horizontal = if (showLabel) 16.dp else 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = if (showLabel) Arrangement.spacedBy(12.dp) else Arrangement.Center,
    ) {
        RuntimeIcon(name = destination.icon, modifier = Modifier.size(24.dp), tint = content)
        if (showLabel) {
            Column(Modifier.weight(1f)) {
                Text(
                    text = destination.navigationTitle(compact = false),
                    style = MaterialTheme.typography.titleSmall,
                    color = content,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = stringResource(destination.labelRes),
                    style = MaterialTheme.typography.labelMedium,
                    color = content,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * 功能名是导航第一层。四格底栏给窄窗和大字号更短的文案，避免英文只剩首字母。
 * 按玻璃底栏两侧 14dp 外边距和 4dp 内边距取保守值，保证两种主题文案一致。
 */
@Composable
fun MainDestination.navigationTitle(compact: Boolean): String {
    if (!compact) return stringResource(subtitleRes)
    val itemWidth = (LocalConfiguration.current.screenWidthDp - 36) / MainDestination.entries.size
    val narrow = itemWidth / LocalDensity.current.fontScale.coerceAtLeast(1f) < 60f
    return stringResource(
        when (this) {
            MainDestination.Home -> R.string.components_tab_home
            MainDestination.Agent -> R.string.components_tab_chat
            MainDestination.Workspace -> if (narrow) R.string.components_tab_work else R.string.components_tab_projects
            MainDestination.Settings -> if (narrow) R.string.components_tab_setup else R.string.components_tab_settings
        },
    )
}

/** 先读屏幕上的功能，再报星名；无文字的中等宽度侧栏也要有完整含义。 */
@Composable
internal fun Modifier.navDescription(destination: MainDestination, compact: Boolean = true): Modifier {
    val purpose = destination.navigationTitle(compact)
    val star = stringResource(destination.labelRes)
    return semantics { contentDescription = "$purpose · $star" }
}

/** 玻璃底栏的显示层和折射层共用排版，避免大字号下两层错位。 */
@Composable
internal fun GlassTabLabel(destination: MainDestination, tint: Color) {
    RuntimeIcon(destination.icon, Modifier.size(22.dp), tint = tint)
    Text(
        text = destination.navigationTitle(compact = true),
        color = tint,
        fontSize = 11.sp,
        lineHeight = 14.sp,
        fontWeight = FontWeight.Medium,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

/** 导航项的语义标记，供自适应外壳渲染测试定位节点。 */
const val NAV_ITEM_TEST_TAG: String = "adaptive-nav-item"
