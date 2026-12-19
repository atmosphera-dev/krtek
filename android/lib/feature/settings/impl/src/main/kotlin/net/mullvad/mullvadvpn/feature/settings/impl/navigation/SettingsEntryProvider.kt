package net.mullvad.mullvadvpn.feature.settings.impl.navigation

import androidx.navigation3.runtime.EntryProviderScope
import net.mullvad.mullvadvpn.core.NavKey2
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.core.animation.slideInHorizontalTransition
import net.mullvad.mullvadvpn.core.animation.topLevelTransition
import net.mullvad.mullvadvpn.core.scene.ListDetailSceneStrategy
import net.mullvad.mullvadvpn.feature.settings.api.DnsCheckNavKey
import net.mullvad.mullvadvpn.feature.settings.api.PingNavKey
import net.mullvad.mullvadvpn.feature.settings.api.PrivacyPolicyNavKey
import net.mullvad.mullvadvpn.feature.settings.api.SettingsNavKey
import net.mullvad.mullvadvpn.feature.settings.impl.PrivacyPolicy
import net.mullvad.mullvadvpn.feature.settings.impl.Settings
import net.mullvad.mullvadvpn.feature.settings.impl.tools.DnsCheck
import net.mullvad.mullvadvpn.feature.settings.impl.tools.Ping

fun EntryProviderScope<NavKey2>.settingsEntry(navigator: Navigator) {
    entry<SettingsNavKey>(metadata = ListDetailSceneStrategy.listPane() + topLevelTransition()) {
        Settings(navigator = navigator)
    }
    entry<PrivacyPolicyNavKey>(
        metadata = ListDetailSceneStrategy.detailPane() + slideInHorizontalTransition()
    ) {
        PrivacyPolicy(navigator, it.isPlayBuild)
    }
    entry<PingNavKey>(
        metadata = ListDetailSceneStrategy.detailPane() + slideInHorizontalTransition()
    ) {
        Ping(navigator)
    }
    entry<DnsCheckNavKey>(
        metadata = ListDetailSceneStrategy.detailPane() + slideInHorizontalTransition()
    ) {
        DnsCheck(navigator)
    }
}
