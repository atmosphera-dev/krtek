package net.mullvad.mullvadvpn.feature.settings.impl

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.lib.common.compose.createUriHook
import net.mullvad.mullvadvpn.lib.common.compose.unlessIsDetail
import net.mullvad.mullvadvpn.lib.common.util.KrtekGitHub
import net.mullvad.mullvadvpn.lib.common.util.appendHideNavOnPlayBuild
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun PrivacyPolicy(navigator: Navigator, isPlayBuild: Boolean) {
    PrivacyPolicyScreen(isPlayBuild, onBack = dropUnlessResumed { navigator.goBack() })
}

@Composable
fun PrivacyPolicyScreen(isPlayBuild: Boolean, onBack: () -> Unit) {
    val uriHandler = LocalUriHandler.current
    val openMullvadPolicy =
        uriHandler.createUriHook(
            stringResource(R.string.privacy_policy_url).appendHideNavOnPlayBuild(isPlayBuild)
        )
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(R.string.privacy_policy_label),
        navigationIcon = { unlessIsDetail { NavigateBackIconButton(onNavigateBack = onBack) } },
    ) { modifier ->
        Column(
            modifier = modifier.verticalScroll(rememberScrollState()).padding(Dimens.sideMarginNew),
            verticalArrangement = Arrangement.spacedBy(Dimens.groupSpacing),
        ) {
            Text(
                stringResource(R.string.krtek_privacy_policy_body),
                style = MaterialTheme.typography.bodyLarge,
            )
            PrimaryTextButton(
                text = stringResource(R.string.krtek_github_link),
                onClick = uriHandler.createUriHook(KrtekGitHub.REPOSITORY_URL),
            )
            PrimaryTextButton(
                text = stringResource(R.string.mullvad_privacy_policy_link),
                onClick = openMullvadPolicy,
            )
        }
    }
}
