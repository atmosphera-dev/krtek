package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.text.NumberFormat
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.lib.ui.designsystem.OutlinedPanel
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import org.koin.androidx.compose.koinViewModel

private const val VISIBLE_PROBES = 8
private val PingField =
    ProbeField(
        R.string.tools_ping_target,
        R.string.tools_ping_example,
        R.string.tools_ping_invalid,
        R.string.tools_ping,
    )

@Composable
internal fun Ping(navigator: Navigator) {
    val viewModel = koinViewModel<PingViewModel>()
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val back = {
        viewModel.stop()
        navigator.goBack()
    }
    BackHandler(onBack = back)
    PingScreen(state, viewModel::edit, viewModel::start, viewModel::stop, back)
}

@Composable
fun PingScreen(
    state: PingState,
    onEdit: (String) -> Unit,
    onPing: () -> Unit,
    onStop: () -> Unit,
    onBack: () -> Unit,
) {
    ToolProbeLayout(R.string.tools_ping, onBack) {
        ToolProbeInput(PingField, state.text, state.running, state.invalid, onEdit, onPing, onStop)
        ToolRouteSection(listOfNotNull(state.route?.let { ToolRouteDisplay(it) }), state.running)
        if (state.destination != null || state.message != null) PingResults(state)
    }
}

@Composable
private fun PingResults(state: PingState) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(stringResource(R.string.tools_ping_results))
        OutlinedPanel(Modifier.fillMaxWidth()) {
            Column(
                modifier =
                    Modifier.padding(
                        horizontal = Dimens.sideMarginNew,
                        vertical = Dimens.smallPadding,
                    ),
                verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
            ) {
                if (state.destination != null) {
                    RouteDetail(stringResource(R.string.tools_ping_resolved_ip))
                    SelectionContainer { ToolAddress(state.destination) }
                } else Text(stringResource(R.string.tools_ping_none))
                state.probes.takeLast(VISIBLE_PROBES).forEachIndexed { index, probe ->
                    PingLine(index + 1, probe)
                }
                if (!state.running) {
                    Column(Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
                        if (state.destination != null) PingTotals(summarizePingProbes(state.probes))
                        state.message?.let {
                            RouteDetail(stringResource(pingMessage(it)), error = true)
                        }
                    }
                }
            }
        }
    }
}

private fun pingMessage(message: PingMessage): Int =
    when (message) {
        PingMessage.LOOKUP_FAILED -> R.string.tools_ping_lookup_failed
        PingMessage.PRIVATE_DNS -> R.string.tools_block_private_dns_ping
        PingMessage.NETWORK_CHANGED -> R.string.tools_ping_network_changed
    }

@Composable
private fun PingLine(sequence: Int, probe: PingProbe) {
    val text =
        when (probe.outcome) {
            PingOutcome.REPLY ->
                stringResource(
                    R.string.tools_milliseconds,
                    formatMilliseconds(checkNotNull(probe.latencyMs)),
                )
            PingOutcome.TIMEOUT -> stringResource(R.string.tools_timeout)
            PingOutcome.UNREACHABLE -> stringResource(R.string.tools_unreachable)
        }
    Row(horizontalArrangement = Arrangement.spacedBy(Dimens.groupSpacing)) {
        Text(
            stringResource(R.string.tools_ping_seq, sequence),
            style = MaterialTheme.typography.bodyMedium,
        )
        RouteDetail(text, error = probe.outcome != PingOutcome.REPLY)
    }
}

@Composable
private fun PingTotals(summary: PingSummary) {
    if (summary.loss == null) {
        Text(stringResource(R.string.tools_ping_zero_sent))
    } else {
        Text(
            stringResource(R.string.tools_ping_counts, summary.sent, summary.received, summary.loss)
        )
        RouteDetail(
            summary.averageMs?.let {
                stringResource(R.string.tools_ping_average, formatMilliseconds(it))
            } ?: stringResource(R.string.tools_ping_no_replies)
        )
    }
}

internal fun formatMilliseconds(milliseconds: Double): String =
    NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 }.format(milliseconds)
