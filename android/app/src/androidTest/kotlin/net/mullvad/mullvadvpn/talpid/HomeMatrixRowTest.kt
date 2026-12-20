package net.mullvad.mullvadvpn.talpid

import java.util.UUID
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mullvad_daemon.management_interface.TunnelState as RpcTunnelState
import net.mullvad.mullvadvpn.lib.model.ErrorStateCause
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.LocalCidrError
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalRuleState
import net.mullvad.mullvadvpn.lib.model.ParameterGenerationError
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.repository.ConnectionProxy
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

internal class HomeMatrixRowTest(
    private val row: HomeMatrixInputsTest,
    private val policy: HomeMatrixPolicyTest,
    private val probes: HomeMatrixProbesTest,
    private val repository: SettingsRepository,
    private val fixture: HomeMatrixFixtureTest,
    private val mullvad: HomeMatrixMullvadTest,
    private val readiness: HomeMatrixReadinessTest,
) {
    private val original = policy.policy
    private val profile = original.homeTunnels.single()
    private val suffix = original.splitDns.suffixes.single()
    private val ordinaryAllowed = row.mullvad || !row.lockdown

    fun exercise() {
        start()
        policy.awaitConnectedAfter()
        healthy()
        unavailable()
        probes.pmtu(checkNotNull(profile.network.mtu))
        dns()
        if (row.lockdown) mullvad.faults(row.mullvad, fixture, ::heldProbes)
    }

    fun roam() {
        start()
        policy.awaitConnectedAfter()
        fixture.withControl("roam-arm", "roam-restore") {
            val before = policy.awaitConnectedAfter()
            fixture.control("roam-change-network-and-hostname")
            policy.awaitConnectedAfter(before)
            probes.home("roam-new-path")
            fixture.mark("roam-old-path-closed")
        }
    }

    fun verifyNestedMode() {
        check(!row.mullvad)
        start()
        if (profile.routeThroughMullvad) {
            policy.awaitHomeStatus { it.state == HomeTunnelState.WaitingForMullvad }
            probes.home("nested-waiting-data", path = "blocked")
            probes.dns("nested-waiting-dns-udp", suffix, "servfail")
            probes.dns("nested-waiting-dns-tcp", suffix, "servfail", tcp = true)
        } else {
            policy.awaitConnectedAfter()
            probes.home("nested-direct-data")
            probes.dns("nested-direct-dns-udp", suffix, "home")
            probes.dns("nested-direct-dns-tcp", suffix, "home", tcp = true)
        }
        probes.ordinary("nested-ordinary-control", ordinaryAllowed)
    }

    fun verifyAutomaticSplitDns() {
        start()
        policy.awaitConnectedAfter()
        val homeRoutes = readiness.captureRoutes()
        val resolver = checkNotNull(original.splitDns.homeResolver).numericAddress
        val rule = ruleFor(listOf(resolver))
        val automatic =
            original.copy(
                enabled = true,
                rules = original.rules + rule,
                splitDns =
                    original.splitDns.copy(
                        pathMode = SplitDnsPathMode.Automatic,
                        localRuleId = rule.id,
                    ),
            )
        replaceRule(automatic, rule, active = true)
        readiness.awaitLocalCapture(rule)
        dnsPair("automatic-local", suffix, "local")

        replaceRule(automatic, rule.copy(enabled = false), active = false)
        readiness.awaitRestoredHome(homeRoutes)
        dnsPair("automatic-tunnel", suffix, "home")

        val connected = policy.awaitConnectedAfter()
        policy.setHomeEnabled(false)
        policy.awaitHomeStatus {
            it.revision > connected.revision && it.state == HomeTunnelState.Inactive
        }
        probes.dns("automatic-unavailable-udp", suffix, "servfail", managedHome = false)
        probes.dns("automatic-unavailable-tcp", suffix, "servfail", tcp = true, managedHome = false)
        probes.dns(
            "automatic-ordinary-control",
            row.ordinarySuffix,
            "ordinary",
            managedHome = false,
        )

        policy.setHomeEnabled(true)
        policy.awaitConnectedAfter(connected)
        replaceRule(automatic, rule, active = true)
        readiness.awaitLocalCapture(rule)
        dnsPair("automatic-local-restored", suffix, "local")
    }

    fun verifyConditionalPause() {
        start()
        check(profile.conditions.enabled)
        policy.awaitHomeStatus {
            val paused = it.state as? HomeTunnelState.PausedByCondition
            paused?.reason is HomePauseReason.MatchingCidr
        }
        unavailableProbes("conditional-paused")
        check(
            repository.settingsUpdates.value?.localNetworkAccess?.homeTunnels?.single()?.enabled ==
                true
        )
    }

    fun verifyConditionalActive() {
        start()
        check(profile.conditions.enabled)
        policy.awaitConnectedAfter()
        probes.home("conditional-resumed")
        probes.dns("conditional-resumed-dns", suffix, "home")
    }

    private fun start() {
        check(profile.enabled && original.splitDns.enabled)
        check(original.splitDns.homeTunnel?.profileId == profile.id)
        check(row.ordinarySuffix != suffix && !row.ordinarySuffix.endsWith(".$suffix"))
        fixture.mark("row-start")
    }

    private fun healthy() {
        row.endpoints.keys.forEach { family -> probes.home("healthy-$family", family) }
        val homeRoutes = readiness.captureRoutes()
        val rule = ruleFor(row.endpoints.values)
        val eligible = original.copy(enabled = true, rules = original.rules + rule)
        replaceRule(eligible, rule, active = true)
        readiness.awaitLocalCapture(rule)
        row.endpoints.keys.forEach { family -> probes.home("local-wins-$family", family, "local") }
        replaceRule(eligible, rule.copy(enabled = false), active = false)
        readiness.awaitRestoredHome(homeRoutes)
        row.endpoints.keys.forEach { family -> probes.home("home-wins-$family", family) }
        policy.replace(original)
        probes.ordinary("ordinary-with-home", ordinaryAllowed)
    }

    private fun unavailable() {
        val before = policy.awaitConnectedAfter()
        policy.setHomeEnabled(false)
        policy.awaitHomeStatus {
            it.revision > before.revision && it.state == HomeTunnelState.Inactive
        }
        unavailableProbes("disabled", managedHome = false)
        policy.setHomeEnabled(true)
        val reenabled = policy.awaitConnectedAfter(before)
        probes.home("reenabled-fresh")
        fixture.withControl("peer-stop", "peer-restart") { unavailableProbes("peer-stopped") }
        policy.awaitConnectedAfter(reenabled)
        probes.home("peer-restarted-fresh")
    }

    private fun unavailableProbes(phase: String, managedHome: Boolean = true) {
        probes.home("$phase-data", path = "blocked")
        probes.dns("$phase-dns-udp", suffix, "servfail", managedHome = managedHome)
        probes.dns("$phase-dns-tcp", suffix, "servfail", tcp = true, managedHome = managedHome)
        probes.ordinary("$phase-ordinary", ordinaryAllowed)
    }

    private fun dns() {
        dnsPair("listed", suffix, "home")
        probes.truncated(suffix)
        val homeRoutes = readiness.captureRoutes()
        val resolver = checkNotNull(original.splitDns.homeResolver).numericAddress
        val rule = ruleFor(listOf(resolver))
        val local =
            original.copy(
                enabled = true,
                rules = original.rules + rule,
                splitDns =
                    original.splitDns.copy(
                        pathMode = SplitDnsPathMode.Local,
                        homeTunnel = null,
                        localRuleId = rule.id,
                    ),
            )
        replaceRule(local, rule, active = true)
        readiness.awaitLocalCapture(rule)
        dnsPair("direct-local-control", suffix, "local")
        replaceRule(local, rule.copy(enabled = false), active = false)
        dnsPair("direct-local-revoked", suffix, "servfail")
        policy.replace(original)
        readiness.awaitRestoredHome(homeRoutes)
        dnsPair("listed-restored", suffix, "home")
        unlistedDnsPair("unlisted", ordinaryAllowed)
        mullvad.withLockdownInverted(row.lockdown) {
            if (row.witnessInvertedOff) fixture.control("lockdown-off-open")
            fixture.mark("lockdown-inverted")
            dnsPair("listed-lockdown-inverted", suffix, "home")
            unlistedDnsPair("unlisted-lockdown-inverted", row.mullvad || row.lockdown)
            if (row.witnessInvertedOff) fixture.control("lockdown-off-close")
        }
        fixture.mark("lockdown-restored")
    }

    private fun heldProbes(phase: String) {
        probes.home("$phase-home")
        probes.ordinary("$phase-ordinary", allowed = false)
    }

    private fun dnsPair(phase: String, domain: String, path: String) {
        probes.dns("$phase-udp", domain, path)
        probes.dns("$phase-tcp", domain, path, tcp = true)
    }

    private fun unlistedDnsPair(phase: String, allowed: Boolean) {
        if (row.mullvad) {
            check(allowed)
            probes.mullvadDns("$phase-udp", tcp = false)
            probes.mullvadDns("$phase-tcp", tcp = true)
        } else {
            dnsPair(phase, row.ordinarySuffix, if (allowed) "ordinary" else "blocked")
        }
    }

    private fun ruleFor(addresses: Collection<String>) =
        LocalBypassRule(
            id = UUID.randomUUID(),
            name = "Home matrix fixture",
            enabled = true,
            cidrs =
                addresses.map(::overlappingLocalPrefix).also { prefixes ->
                    val ordinary = checkNotNull(LocalCidr.parseAddress(row.ordinary))
                    check(prefixes.none { it.contains(ordinary) })
                },
        )

    private fun overlappingLocalPrefix(address: String): LocalCidr {
        // Home uses host routes. Overlap them without triggering equal-prefix validation.
        val prefix = if (':' in address) 127 else 31
        return LocalCidr.parse("$address/$prefix")
            .fold(
                { invalid ->
                    check(invalid is LocalCidrError.Noncanonical)
                    checkNotNull(LocalCidr.parse(invalid.suggested).getOrNull())
                },
                { it },
            )
    }

    private fun replaceRule(
        containing: LocalNetworkAccess,
        rule: LocalBypassRule,
        active: Boolean,
    ) = runBlocking {
        val before = repository.localNetworkStatus.value?.revision
        policy.replace(
            containing.copy(rules = containing.rules.map { if (it.id == rule.id) rule else it })
        )
        withTimeout(30_000) {
            repository.localNetworkStatus.filterNotNull().first { sample ->
                (before == null || sample.revision > before) &&
                    sample.rules.any { status ->
                        status.id == rule.id &&
                            if (active) status.state == LocalRuleState.Forwarding
                            else status.state is LocalRuleState.Inactive
                    }
            }
        }
        Unit
    }
}

internal class HomeMatrixMullvadTest(
    private val harness: LocalNetworkDeliveryInstrumentedTest,
    private val repository: SettingsRepository,
    private val connection: ConnectionProxy,
) {
    fun withLockdownInverted(original: Boolean, block: () -> Unit) {
        val settings = PartialLockdownSettingsTest(harness::shell)
        check(settings.read() == original)
        AutoCloseable { settings.set(original) }
            .use {
                settings.set(!original)
                block()
            }
    }

    fun faults(connected: Boolean, fixture: HomeMatrixFixtureTest, heldProbes: (String) -> Unit) {
        harness.withOrderedTunnelEvents { events ->
            AutoCloseable { restoreMullvad(connected) }
                .use {
                    if (connected) harness.disconnect(connection)
                    fixture.withControl("hold-connecting", "release-connecting") {
                        val start = events.cursor()
                        runBlocking { check(connection.connect().isRight()) }
                        runBlocking {
                            withTimeout(30_000) {
                                events.await(start) { it is RpcTunnelState.State.Connecting }
                            }
                        }
                        awaitMullvad { it is TunnelState.Connecting }
                        heldProbes("connecting")
                        check(awaitMullvad { true } is TunnelState.Connecting)
                        check(
                            events.lifecycleSince(start).last() is RpcTunnelState.State.Connecting
                        )
                        harness.disconnect(connection)
                    }
                    parameterError(events, heldProbes)
                }
        }
    }

    private fun parameterError(
        events: LocalNetworkDeliveryInstrumentedTest.OrderedTunnelEvents,
        heldProbes: (String) -> Unit,
    ) {
        runBlocking {
            harness.withEmptyRelayList(repository) {
                val start = events.cursor()
                check(connection.connect().isRight())
                withTimeout(60_000) { events.await(start) { it is RpcTunnelState.State.Error } }
                val error = awaitMullvad { it is TunnelState.Error } as TunnelState.Error
                check(error.errorState.isBlocking)
                check(
                    error.errorState.cause ==
                        ErrorStateCause.TunnelParameterError(
                            ParameterGenerationError.NoMatchingRelay
                        )
                )
                heldProbes("parameter-error")
                check(awaitMullvad { true } == error)
                check(events.lifecycleSince(start).last() is RpcTunnelState.State.Error)
                harness.disconnect(connection)
            }
        }
    }

    private fun restoreMullvad(connected: Boolean) {
        if (awaitMullvad { true } !is TunnelState.Disconnected) harness.disconnect(connection)
        if (connected) harness.connect(connection)
    }

    private fun awaitMullvad(predicate: (TunnelState) -> Boolean): TunnelState = runBlocking {
        withTimeout(30_000) { connection.tunnelState.first(predicate) }
    }
}
