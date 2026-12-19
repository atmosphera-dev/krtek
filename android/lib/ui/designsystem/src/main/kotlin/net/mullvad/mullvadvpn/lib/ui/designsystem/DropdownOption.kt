package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable

@Immutable
data class DropdownOption(
    val id: String,
    val title: String,
    val subtitle: String? = null,
    val enabled: Boolean = true,
    val icon: (@Composable () -> Unit)? = null,
    val testTag: String? = null,
)
