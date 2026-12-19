package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.contentColorFor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupCornerRadius
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupShape

@Composable
fun SectionHeading(
    text: String,
    modifier: Modifier = Modifier,
    style: TextStyle = MaterialTheme.typography.titleSmall,
    inset: Dp = Dimens.miniPadding,
    color: Color = MaterialTheme.colorScheme.onBackground,
    announceHeading: Boolean = true,
) {
    Text(
        text = text,
        modifier =
            modifier
                .padding(start = inset)
                .then(if (announceHeading) Modifier.semantics { heading() } else Modifier),
        color = color,
        style = style,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

/** A group owns the outline and hairlines. Its list items use [Position.Middle]. */
@Composable
fun ListGroup(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    OutlinedPanel(
        modifier = modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.outlineVariant,
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(Dimens.listItemDivider)) { content() }
    }
}

/** Scrollable group for lists that can grow beyond a screenful. */
@Composable
fun ListGroup(
    state: LazyListState,
    modifier: Modifier = Modifier,
    content: LazyListScope.() -> Unit,
) {
    ListGroup(modifier) {
        LazyColumn(
            state = state,
            verticalArrangement = Arrangement.spacedBy(Dimens.listItemDivider),
            content = content,
        )
    }
}

/** Emit rows of a section into the screen's lazy list. [key] must be stable within that section. */
fun <T> LazyListScope.listGroup(
    sectionKey: String,
    rows: List<T>,
    key: (T) -> String,
    contentType: ((T) -> Any?)? = null,
    rowContent: @Composable (T) -> Unit,
) {
    itemsIndexed(
        items = rows,
        key = { _, row -> "${sectionKey.length}:$sectionKey${key(row)}" },
        contentType = { _, row -> contentType?.invoke(row) },
    ) { index, row ->
        ListGroupRow(listGroupPosition(index, rows.size), Modifier.animateItem()) {
            rowContent(row)
        }
    }
}

internal fun listGroupPosition(index: Int, count: Int): Position =
    when {
        count == 1 -> Position.Single
        index == 0 -> Position.Top
        index == count - 1 -> Position.Bottom
        else -> Position.Middle
    }

@Composable
private fun ListGroupRow(
    position: Position,
    modifier: Modifier,
    content: @Composable () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val top = position == Position.Top || position == Position.Single
    val bottom = position == Position.Bottom || position == Position.Single
    val topRadius = if (top) GroupCornerRadius else 0.dp
    val bottomRadius = if (bottom) GroupCornerRadius else 0.dp
    val shape = RoundedCornerShape(topRadius, topRadius, bottomRadius, bottomRadius)
    val thickness = Dimens.thinBorderWidth
    Box(
        modifier.fillMaxWidth().clip(shape).background(colors.surfaceContainer).drawWithContent {
            drawContent()
            val stroke = thickness.toPx()
            drawPath(
                path =
                    listGroupOutline(
                        size = size,
                        inset = stroke / 2,
                        radius = GroupCornerRadius.toPx() - stroke / 2,
                        top = top,
                        bottom = bottom,
                    ),
                color = colors.outlineVariant,
                style = Stroke(stroke),
            )
            if (!top) {
                drawLine(
                    color = colors.outlineVariant,
                    start = Offset(0f, stroke / 2),
                    end = Offset(size.width, stroke / 2),
                    strokeWidth = stroke,
                )
            }
        }
    ) {
        content()
    }
}

private fun listGroupOutline(
    size: Size,
    inset: Float,
    radius: Float,
    top: Boolean,
    bottom: Boolean,
): Path =
    Path().apply {
        val left = inset
        val right = size.width - inset
        val cap = radius.coerceIn(0f, ((right - left) / 2).coerceAtLeast(0f))
        val diameter = cap * 2
        val lowerEdge = size.height - inset
        if (top) {
            moveTo(left, inset + cap)
            arcTo(
                Rect(left, inset, left + diameter, inset + diameter),
                HalfTurn,
                QuarterTurn,
                false,
            )
            arcTo(
                Rect(right - diameter, inset, right, inset + diameter),
                ThreeQuarterTurn,
                QuarterTurn,
                false,
            )
        } else {
            moveTo(left, 0f)
            moveTo(right, 0f)
        }
        if (bottom) {
            arcTo(
                Rect(right - diameter, lowerEdge - diameter, right, lowerEdge),
                0f,
                QuarterTurn,
                false,
            )
            arcTo(
                Rect(left, lowerEdge - diameter, left + diameter, lowerEdge),
                QuarterTurn,
                QuarterTurn,
                false,
            )
        } else {
            lineTo(right, size.height)
            moveTo(left, size.height)
        }
        lineTo(left, if (top) inset + cap else 0f)
    }

private const val QuarterTurn = 90f
private const val HalfTurn = 2 * QuarterTurn
private const val ThreeQuarterTurn = HalfTurn + QuarterTurn

@Composable
fun OutlinedPanel(
    modifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.surfaceContainerHighest,
    contentColor: Color = contentColorFor(color),
    border: BorderStroke =
        BorderStroke(Dimens.thinBorderWidth, MaterialTheme.colorScheme.outlineVariant),
    content: @Composable () -> Unit,
) {
    Surface(
        modifier = modifier,
        shape = GroupShape,
        color = color,
        contentColor = contentColor,
        border = border,
        content = content,
    )
}
