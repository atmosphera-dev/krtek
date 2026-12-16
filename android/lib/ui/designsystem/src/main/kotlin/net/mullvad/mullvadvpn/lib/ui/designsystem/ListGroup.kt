package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.contentColorFor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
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
