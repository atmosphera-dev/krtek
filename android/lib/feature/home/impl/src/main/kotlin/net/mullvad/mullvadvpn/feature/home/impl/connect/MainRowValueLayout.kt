package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.constrainWidth
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun MainRowValueLayout(title: @Composable () -> Unit, value: @Composable () -> Unit) {
    val inlineGap = Dimens.smallPadding
    val stackedGap = Dimens.tinyPadding
    Layout(
        content = {
            Box { title() }
            Box { value() }
        },
        modifier =
            Modifier.fillMaxWidth()
                .padding(vertical = Dimens.smallPadding)
                .padding(end = Dimens.mediumPadding),
        measurePolicy =
            remember(inlineGap, stackedGap) { MainRowValueMeasurePolicy(inlineGap, stackedGap) },
    )
}

internal fun rowValueFitsAlongside(width: Int, title: Int, value: Int, gap: Int): Boolean =
    title.toLong() + value + gap <= width

// The containing list item asks for its intrinsic height before measuring the content.
// Use the same line-break rule in both passes so a second line always gets room.
private class MainRowValueMeasurePolicy(private val inlineGap: Dp, private val stackedGap: Dp) :
    MeasurePolicy {
    override fun IntrinsicMeasureScope.minIntrinsicWidth(
        measurables: List<IntrinsicMeasurable>,
        height: Int,
    ): Int = measurables.maxOf { it.minIntrinsicWidth(height) }

    override fun IntrinsicMeasureScope.maxIntrinsicWidth(
        measurables: List<IntrinsicMeasurable>,
        height: Int,
    ): Int = measurables.sumOf { it.maxIntrinsicWidth(height) } + inlineGap.roundToPx()

    override fun IntrinsicMeasureScope.minIntrinsicHeight(
        measurables: List<IntrinsicMeasurable>,
        width: Int,
    ): Int {
        val (title, value) = measurables
        val titleHeight = title.minIntrinsicHeight(width)
        val valueHeight = value.minIntrinsicHeight(width)
        return if (fitsAlongside(measurables, width, inlineGap.roundToPx())) {
            maxOf(titleHeight, valueHeight)
        } else {
            titleHeight + stackedGap.roundToPx() + valueHeight
        }
    }

    override fun MeasureScope.measure(
        measurables: List<Measurable>,
        constraints: Constraints,
    ): MeasureResult {
        val childConstraints = constraints.copy(minWidth = 0, minHeight = 0)
        val (title, value) = measurables.map { it.measure(childConstraints) }
        val width = constraints.constrainWidth(title.width + inlineGap.roundToPx() + value.width)
        val singleLine = fitsAlongside(measurables, width, inlineGap.roundToPx())
        val gap = stackedGap.roundToPx()
        val height =
            if (singleLine) maxOf(title.height, value.height) else title.height + gap + value.height
        return layout(width, height.coerceIn(constraints.minHeight, constraints.maxHeight)) {
            if (singleLine) {
                title.placeRelative(0, (height - title.height) / 2)
                value.placeRelative(width - value.width, (height - value.height) / 2)
            } else {
                title.placeRelative(0, 0)
                value.placeRelative(0, title.height + gap)
            }
        }
    }

    private fun fitsAlongside(items: List<IntrinsicMeasurable>, width: Int, gap: Int): Boolean {
        val (title, value) = items.map { it.maxIntrinsicWidth(Constraints.Infinity) }
        return rowValueFitsAlongside(width, title, value, gap)
    }
}
