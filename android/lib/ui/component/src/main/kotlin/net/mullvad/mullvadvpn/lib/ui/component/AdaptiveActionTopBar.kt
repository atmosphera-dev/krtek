package net.mullvad.mullvadvpn.lib.ui.component

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AdaptiveActionTopBar(
    title: String,
    navigationIcon: @Composable () -> Unit,
    actions: @Composable RowScope.() -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Layout(
        modifier =
            Modifier.fillMaxWidth()
                .background(colors.background)
                .windowInsetsPadding(TopAppBarDefaults.windowInsets),
        content = {
            Box { navigationIcon() }
            Row(verticalAlignment = Alignment.CenterVertically, content = actions)
            Text(
                title,
                modifier = Modifier.semantics { heading() },
                color = colors.onBackground,
                style = MaterialTheme.typography.titleLarge,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        },
    ) { (navigation, actionRow, heading), constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val edge = 4.dp.roundToPx()
        val titleInset = 16.dp.roundToPx()
        val width = constraints.maxWidth
        val action = actionRow.measure(loose)
        val nav = navigation.measure(loose.copy(maxWidth = (width - action.width).coerceAtLeast(0)))
        val start = (nav.width + edge * 2).coerceAtLeast(titleInset)
        val available = (width - start - action.width).coerceAtLeast(0)
        val below = heading.maxIntrinsicWidth(loose.maxHeight) > available
        val titleWidth = if (below) (width - 2 * titleInset).coerceAtLeast(0) else available
        val label = heading.measure(loose.copy(maxWidth = titleWidth))
        val rowHeight =
            maxOf(64.dp.roundToPx(), nav.height, action.height, if (below) 0 else label.height)
        val titleHeight = if (below) label.height + 8.dp.roundToPx() else 0
        layout(width, rowHeight + titleHeight) {
            nav.placeRelative(edge, (rowHeight - nav.height) / 2)
            action.placeRelative(width - action.width, (rowHeight - action.height) / 2)
            if (below) {
                label.placeRelative(titleInset, rowHeight)
            } else {
                label.placeRelative(start, (rowHeight - label.height) / 2)
            }
        }
    }
}
