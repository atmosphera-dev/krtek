package net.mullvad.mullvadvpn.screen.splash

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import net.mullvad.mullvadvpn.R
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.isDisguise
import net.mullvad.mullvadvpn.lib.ui.component.griditem.AppIconArtwork
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

/** Icon and name of the active identity, shown while the app waits for its service. */
@Composable
fun IdentityLaunchContent(identity: AppObfuscation, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        AppIconArtwork(
            appIcon = identity.iconId,
            modifier = Modifier.size(Dimens.splashLogoSize),
        )
        Text(
            text = stringResource(id = identity.labelId),
            style = MaterialTheme.typography.titleLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(top = Dimens.mediumPadding),
        )
        // Names the Krtek service, so a disguise must not show it
        if (!isDisguise(identity)) {
            Text(
                text = stringResource(id = R.string.connecting_to_daemon),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier =
                    Modifier.padding(top = Dimens.mediumPadding)
                        .padding(horizontal = Dimens.sideMargin),
                textAlign = TextAlign.Center,
            )
        }
    }
}
