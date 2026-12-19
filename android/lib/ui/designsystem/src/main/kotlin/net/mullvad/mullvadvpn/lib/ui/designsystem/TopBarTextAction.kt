package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
fun TopBarTextAction(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    busy: Boolean = false,
) {
    PrimaryTextButton(
        text = text,
        onClick = onClick,
        modifier = modifier.padding(end = 4.dp).sizeIn(minWidth = 48.dp, minHeight = 48.dp),
        isEnabled = enabled,
        isLoading = busy,
        colors =
            ButtonDefaults.textButtonColors(
                contentColor = MaterialTheme.colorScheme.positive,
                disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
            ),
        contentPadding = PaddingValues(horizontal = 12.dp),
    )
}
