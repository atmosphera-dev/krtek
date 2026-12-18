package net.mullvad.mullvadvpn.feature.home.impl.playground

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainBlockedWhileConnecting
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainConnectionHero
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainMullvadActions
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainMullvadGroup
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainWireGuardGroup
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotPreview
import net.mullvad.mullvadvpn.feature.home.impl.connect.mullvadStatus
import net.mullvad.mullvadvpn.feature.home.impl.connect.wireGuardStatus
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.PaletteTokens
import org.koin.androidx.compose.koinViewModel

private const val ActiveChipTintAlpha = 0.16f

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun Playground(navigator: Navigator) {
    val viewModel = koinViewModel<PlaygroundViewModel>()
    val state by viewModel.simulation.state.collectAsStateWithLifecycle()
    val artwork by viewModel.artwork.collectAsStateWithLifecycle()
    val launchPicker = rememberArtworkPicker(viewModel)
    val error by viewModel.loadError.collectAsStateWithLifecycle()
    val onBack = dropUnlessResumed { navigator.goBack() }
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(R.string.playground),
        navigationIcon = { NavigateBackIconButton(onNavigateBack = onBack) },
    ) { modifier ->
        Box(modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(
                modifier =
                    Modifier.widthIn(max = Dimens.connectionCardMaxWidth)
                        .fillMaxWidth()
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = Dimens.mediumPadding)
                        .padding(bottom = Dimens.mediumPadding),
                verticalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
            ) {
                PlaygroundHero(
                    state,
                    MascotPreview(
                        state.showStars,
                        state.reduceMotion,
                        state.animationSpeed,
                        artwork,
                    ),
                    viewModel.simulation,
                )
                PlaygroundControls(state, viewModel.simulation)
                ArtworkControls(artwork, error, launchPicker, viewModel::resetArtwork)
            }
        }
    }
}

@Composable
private fun PlaygroundHero(
    state: PlaygroundState,
    preview: MascotPreview,
    simulation: PlaygroundSimulation,
) {
    val fake = state.previewConnectState()
    val mullvad = mullvadStatus(fake.tunnelState)
    val wireGuardEnabled = state.connections.wireGuard != PreviewLink.Off
    val wireGuard = wireGuardStatus(wireGuardEnabled, fake.wireGuard.carrier)
    val mullvadEnabled = state.connections.mullvad != PreviewLink.Off
    MainConnectionHero(fake, mullvad, wireGuard, compact = true, preview = preview)
    if (state.connections.showsConnectingBanner(state.lockdown)) {
        MainBlockedWhileConnecting(
            detail =
                if (state.connections.mullvad == PreviewLink.Connecting)
                    R.string.main_blocked_while_connecting_detail
                else R.string.playground_wireguard_blocked_detail,
            reduceMotion = state.reduceMotion,
        )
    }
    StateButtons(state.connections, simulation::select)
    var expanded by rememberSaveable(mullvadEnabled) { mutableStateOf(false) }
    MainMullvadGroup(
        fake,
        mullvad,
        expanded,
        { expanded = !expanded },
        MainMullvadActions(
            toggle = { simulation.toggle(PreviewTunnel.Mullvad, !mullvadEnabled) },
            reconnect = { simulation.toggle(PreviewTunnel.Mullvad, true) },
            location = null,
            feature = {},
        ),
    )
    MainWireGuardGroup(
        fake.wireGuard,
        wireGuard,
        { _, enabled -> simulation.toggle(PreviewTunnel.WireGuard, enabled) },
        null,
    )
}

@Composable
private fun StateButtons(connections: PreviewConnections, onSelect: (PreviewPreset) -> Unit) {
    val accent = PaletteTokens.HatYellow
    val colorScheme = MaterialTheme.colorScheme
    Column {
        SectionHeading(
            stringResource(R.string.playground_states),
            style = MaterialTheme.typography.titleMedium,
            inset = 0.dp,
            color = LocalContentColor.current,
            announceHeading = false,
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(Dimens.tinyPadding)) {
            PreviewPreset.entries.forEach { preset ->
                val active = isPreviewOptionActive(connections, preset)
                FilterChip(
                    modifier = Modifier.testTag("playground_preset_${preset.name}"),
                    selected = active,
                    onClick = { onSelect(preset) },
                    label = { PlaygroundLabel(stringResource(preset.label)) },
                    colors =
                        FilterChipDefaults.filterChipColors(
                            labelColor = colorScheme.onSurfaceVariant,
                            selectedContainerColor = accent.copy(alpha = ActiveChipTintAlpha),
                            selectedLabelColor = accent,
                        ),
                    border =
                        FilterChipDefaults.filterChipBorder(
                            enabled = true,
                            selected = active,
                            borderColor = colorScheme.outlineVariant,
                            selectedBorderColor = accent,
                        ),
                )
            }
        }
    }
}

@Composable
internal fun PlaygroundLabel(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier = modifier, maxLines = 1, overflow = TextOverflow.Ellipsis)
}
