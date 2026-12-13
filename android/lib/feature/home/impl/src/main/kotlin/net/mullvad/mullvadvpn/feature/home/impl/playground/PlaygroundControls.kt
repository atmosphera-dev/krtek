package net.mullvad.mullvadvpn.feature.home.impl.playground

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Slider
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import net.mullvad.mullvadvpn.feature.home.impl.connect.MaxAnimationSpeed
import net.mullvad.mullvadvpn.feature.home.impl.connect.MinAnimationSpeed
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun PlaygroundControls(state: PlaygroundState, simulation: PlaygroundSimulation) {
    ListGroup {
        SwitchListItem(
            title = stringResource(R.string.playground_block_without_vpn),
            isToggled = state.lockdown,
            onCellClicked = simulation::setLockdown,
            position = Position.Middle,
        )
        SwitchListItem(
            title = stringResource(R.string.playground_show_stars),
            isToggled = state.showStars,
            onCellClicked = simulation::setShowStars,
            position = Position.Middle,
        )
        SwitchListItem(
            title = stringResource(R.string.playground_reduce_motion),
            isToggled = state.reduceMotion,
            onCellClicked = simulation::setReduceMotion,
            position = Position.Middle,
        )
    }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SwitchListItem(
            title = stringResource(R.string.playground_auto_cycle),
            isToggled = state.autoCycle,
            onCellClicked = simulation::setAutoCycle,
        )
        PreviewSlider(
            stringResource(R.string.playground_connecting_duration, state.connectingSeconds),
            state.connectingSeconds,
            MinConnectingSeconds..MaxConnectingSeconds,
            simulation::setConnectingSeconds,
        )
        PreviewSlider(
            stringResource(R.string.playground_animation_speed, state.animationSpeed),
            state.animationSpeed,
            MinAnimationSpeed..MaxAnimationSpeed,
            simulation::setAnimationSpeed,
        )
    }
}

@Composable
private fun PreviewSlider(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    onChange: (Float) -> Unit,
) {
    Column {
        PlaygroundLabel(label)
        Slider(
            value = value,
            valueRange = range,
            onValueChange = onChange,
            modifier = Modifier.fillMaxWidth().semantics { contentDescription = label },
        )
    }
}
