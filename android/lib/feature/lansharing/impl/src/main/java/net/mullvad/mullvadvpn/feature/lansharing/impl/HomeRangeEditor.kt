package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaInactive
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
internal fun HomeRangeEditor(
    profileRoutes: List<String>,
    ranges: List<String>,
    enabled: Boolean,
    onUpdate: (List<String>) -> Unit,
    suggestion: String? = null,
) {
    val focus = LocalFocusManager.current
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.home_tunnel_route_choices))
        ListGroup {
            homeDefaultRoutes(profileRoutes).forEach { HomeDefaultRoute(it) }
            ranges.forEachIndexed { index, range ->
                HomeRangeField(
                    index = index,
                    range = range,
                    enabled = enabled,
                    suggested = index == 0 && range == suggestion,
                    onChange = { text ->
                        onUpdate(ranges.toMutableList().apply { set(index, text) })
                    },
                    onRemove = {
                        focus.clearFocus()
                        onUpdate(ranges.toMutableList().apply { removeAt(index) })
                    },
                )
            }
            Row(
                Modifier.fillMaxWidth()
                    .background(MaterialTheme.colorScheme.surfaceContainer)
                    .padding(horizontal = Dimens.miniPadding)
            ) {
                PrimaryTextButton(
                    text = stringResource(R.string.home_tunnel_range_add),
                    leadingIcon = { Icon(Icons.Rounded.Add, contentDescription = null) },
                    modifier = Modifier.testTag("home_tunnel_add_range"),
                    isEnabled = enabled,
                    onClick = { onUpdate(ranges + "") },
                )
            }
        }
    }
}

@Composable
private fun HomeDefaultRoute(prefix: String) {
    val muted = MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaInactive)
    Row(
        Modifier.fillMaxWidth()
            .background(MaterialTheme.colorScheme.surfaceContainer)
            .testTag("home_tunnel_route_$prefix")
            .semantics { disabled() }
            .padding(horizontal = Dimens.mediumPadding, vertical = Dimens.smallPadding),
        horizontalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Block, contentDescription = null, tint = muted)
        Column {
            Text(prefix, color = muted, style = MaterialTheme.typography.bodyLarge)
            Text(
                stringResource(R.string.home_tunnel_profile_default_route),
                color = muted,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

@Composable
private fun HomeRangeField(
    index: Int,
    range: String,
    enabled: Boolean,
    suggested: Boolean,
    onChange: (String) -> Unit,
    onRemove: () -> Unit,
) {
    val label = stringResource(R.string.home_tunnel_range_input, index + 1)
    Row(
        Modifier.fillMaxWidth()
            .background(MaterialTheme.colorScheme.surfaceContainer)
            .testTag("home_tunnel_route_$range")
            .padding(
                start = Dimens.mediumPadding,
                end = Dimens.miniPadding,
                top = Dimens.smallPadding,
                bottom = Dimens.smallPadding,
            ),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(Dimens.miniPadding),
        ) {
            OutlinedTextField(
                value = range,
                onValueChange = onChange,
                modifier =
                    Modifier.fillMaxWidth().testTag("home_tunnel_range_input_$index").semantics {
                        contentDescription = label
                    },
                enabled = enabled,
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii),
                textStyle = MaterialTheme.typography.bodyLarge,
                colors =
                    OutlinedTextFieldDefaults.colors(
                        focusedContainerColor = MaterialTheme.colorScheme.background,
                        unfocusedContainerColor = MaterialTheme.colorScheme.background,
                        focusedBorderColor = MaterialTheme.colorScheme.positive,
                        unfocusedBorderColor = MaterialTheme.colorScheme.outlineVariant,
                        cursorColor = MaterialTheme.colorScheme.positive,
                    ),
            )
            if (suggested) {
                ScreenDescription(
                    stringResource(R.string.home_tunnel_range_suggestion),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        IconButton(onClick = onRemove, enabled = enabled) {
            Icon(
                Icons.Rounded.Close,
                stringResource(R.string.home_tunnel_range_remove, index + 1),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
