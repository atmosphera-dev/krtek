package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaInactive

@Composable
internal fun HomeRangeEditor(
    profileRoutes: List<String>,
    ranges: List<String>,
    enabled: Boolean,
    onUpdate: (List<String>) -> Unit,
    suggestion: String? = null,
) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.home_tunnel_route_choices))
        val blocked = homeDefaultRoutes(profileRoutes)
        if (blocked.isNotEmpty())
            ListGroup {
                blocked.forEach { HomeDefaultRoute(it) }
            }
        RepeatedTextFields(
            values = ranges,
            labels =
                RepeatedFieldLabels(
                    R.string.home_tunnel_range_input,
                    R.string.home_tunnel_range_example,
                    R.string.home_tunnel_range_add,
                    R.string.home_tunnel_range_remove,
                    { "home_tunnel_range_input_$it" },
                    "home_tunnel_add_range",
                    { "home_tunnel_remove_range_$it" },
                ),
            enabled = enabled,
            onUpdate = onUpdate,
            rowError = { row ->
                row.text.takeIf(String::isNotEmpty)?.let {
                    val network = LocalCidr.parseNetwork(it).getOrNull()
                    when {
                        network == null -> R.string.home_tunnel_range_invalid
                        network.prefix == 0 -> R.string.home_tunnel_default_routes
                        else -> null
                    }
                }
            },
            rowSupportingText = { row ->
                if (row.text == suggestion) {
                    ScreenDescription(
                        stringResource(R.string.home_tunnel_range_suggestion),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            },
        )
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
