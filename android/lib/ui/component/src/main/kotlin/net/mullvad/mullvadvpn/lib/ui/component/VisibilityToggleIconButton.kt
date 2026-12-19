package net.mullvad.mullvadvpn.lib.ui.component

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

@Composable
fun VisibilityToggleIconButton(
    visible: Boolean,
    enabled: Boolean,
    showContentDescription: String,
    hideContentDescription: String,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    TopBarIconAction(
        icon = if (visible) Icons.Outlined.VisibilityOff else Icons.Outlined.Visibility,
        contentDescription =
            visibilityToggleDescription(
                visible,
                showContentDescription,
                hideContentDescription,
            ),
        enabled = enabled,
        onClick = onToggle,
        modifier = modifier,
    )
}

internal fun visibilityToggleDescription(
    visible: Boolean,
    showContentDescription: String,
    hideContentDescription: String,
): String = if (visible) hideContentDescription else showContentDescription
