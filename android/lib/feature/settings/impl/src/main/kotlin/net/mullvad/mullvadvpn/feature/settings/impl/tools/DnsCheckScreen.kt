package net.mullvad.mullvadvpn.feature.settings.impl.tools

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.text.font.FontWeight
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer
import net.mullvad.mullvadvpn.lib.model.DnsCheckOutcome
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.ui.designsystem.ListGroup
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadListItem
import net.mullvad.mullvadvpn.lib.ui.designsystem.Position
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import org.koin.androidx.compose.koinViewModel

private const val RCODE_NXDOMAIN = 3
private const val RCODE_REFUSED = 5
private val DnsField =
    ProbeField(
        R.string.tools_dns_domain,
        R.string.tools_dns_example,
        R.string.tools_dns_invalid,
        R.string.tools_check,
    )

@Composable
internal fun DnsCheck(navigator: Navigator) {
    val viewModel = koinViewModel<DnsCheckViewModel>()
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val back = {
        viewModel.stop()
        navigator.goBack()
    }
    BackHandler(onBack = back)
    DnsCheckScreen(state, viewModel::edit, viewModel::start, back)
}

@Composable
fun DnsCheckScreen(
    state: DnsCheckState,
    onEdit: (String) -> Unit,
    onCheck: () -> Unit,
    onBack: () -> Unit,
) {
    ToolProbeLayout(R.string.tools_dns_check, onBack) {
        ToolProbeInput(DnsField, state.text, state.running, state.invalid, onEdit, onCheck)
        ToolRouteSection(dnsRouteDisplays(state.answers.orEmpty()), state.running)
        state.answers?.let { DnsAnswers(it) }
    }
}

internal fun dnsRouteDisplays(answers: List<DnsCheckAnswer>): List<ToolRouteDisplay> {
    val routes = answers.groupBy { it.route to it.server }
    return routes.map { (key, group) ->
        ToolRouteDisplay(
            key.first,
            key.second,
            dns = true,
            family = group.singleOrNull()?.ipv6?.takeIf { routes.size > 1 },
        )
    }
}

@Composable
private fun DnsAnswers(answers: List<DnsCheckAnswer>) {
    Column(
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        SectionHeading(stringResource(R.string.tools_dns_answers))
        ListGroup {
            if (answers.isEmpty()) ToolValueRow(stringResource(R.string.tools_dns_unavailable))
            answers.forEach { DnsAnswerRow(it) }
            val latency = answers.filter { it.server != null }.maxOfOrNull { it.latencyMs }
            latency?.let {
                ToolValueRow(
                    stringResource(R.string.tools_dns_latency),
                    stringResource(R.string.tools_milliseconds, it.toString()),
                )
            }
        }
    }
}

@Composable
private fun DnsAnswerRow(answer: DnsCheckAnswer) {
    MullvadListItem(position = Position.Middle) {
        Column(
            modifier =
                Modifier.padding(vertical = Dimens.smallPadding, horizontal = Dimens.tinyPadding),
            verticalArrangement = Arrangement.spacedBy(Dimens.tinyPadding),
        ) {
            Text(
                stringResource(if (answer.ipv6) R.string.tools_dns_aaaa else R.string.tools_dns_a),
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
            DnsStatus(answer)
            if (answer.addresses.isNotEmpty()) {
                SelectionContainer { Column { answer.addresses.forEach { ToolAddress(it) } } }
            } else if (answer.responseCode == 0)
                RouteDetail(stringResource(R.string.tools_dns_no_records))
        }
    }
}

@Composable
private fun DnsStatus(answer: DnsCheckAnswer) {
    val code = answer.responseCode
    val label = dnsStatusLabel(code, answer.outcome)
    RouteDetail(
        if (label == R.string.tools_dns_rcode) stringResource(label, checkNotNull(code))
        else stringResource(label),
        error = code != 0,
    )
    dnsStatusDetail(answer)?.let { RouteDetail(stringResource(it), error = true) }
}

internal fun dnsStatusLabel(code: Int?, outcome: DnsCheckOutcome): Int =
    when (code) {
        0 -> R.string.tools_dns_noerror
        2 -> R.string.tools_dns_servfail
        RCODE_NXDOMAIN -> R.string.tools_dns_nxdomain
        RCODE_REFUSED -> R.string.tools_dns_refused
        null ->
            when (outcome) {
                DnsCheckOutcome.BLOCKED -> R.string.tools_route_blocked
                DnsCheckOutcome.TIMEOUT -> R.string.tools_timeout
                else -> R.string.tools_dns_unavailable
            }
        else -> R.string.tools_dns_rcode
    }

internal fun dnsStatusDetail(answer: DnsCheckAnswer): Int? =
    when {
        answer.route.blockReason == ToolBlockReason.SPLIT_DNS_UNAVAILABLE ->
            R.string.tools_dns_split_servfail_detail
        answer.route.blockReason == ToolBlockReason.PRIVATE_DNS -> R.string.tools_block_private_dns
        answer.responseCode == RCODE_NXDOMAIN -> R.string.tools_dns_nxdomain_detail
        answer.responseCode == 2 -> R.string.tools_dns_servfail_detail
        answer.outcome == DnsCheckOutcome.TIMEOUT -> R.string.tools_dns_timeout_detail
        else -> null
    }
