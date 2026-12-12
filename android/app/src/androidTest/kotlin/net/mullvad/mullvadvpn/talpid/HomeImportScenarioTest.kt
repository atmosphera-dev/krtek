package net.mullvad.mullvadvpn.talpid

import java.time.Instant
import java.time.temporal.ChronoUnit
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

internal class HomeImportScenarioTest(
    private val ui: HomeImportUiTest,
    private val repository: SettingsRepository,
    private val fixture: HomeMatrixFixtureTest,
    private val audit: HomeImportAuditTest,
) {
    fun exercise(resume: String?) {
        val baseline = if (resume == null) policy() else policy { it.homeTunnels.size == 1 }
        ui.open()
        if (resume == null) initial(baseline) else resumed(baseline.homeTunnels.single(), resume)
    }

    private fun initial(baseline: LocalNetworkAccess) {
        withCameraDenied(baseline) { unchanged ->
            previewThenCancel(unchanged) { ui.paste(audit.config.text) }
            previewThenCancel(unchanged, ui::document)
            previewThenCancel(unchanged) { ui.manual(audit.config.manualFields()) }
            ui.paste(audit.config.text)
            saveAndEnable(baseline, unchanged)
        }
    }

    fun cameraQrIntake() {
        val baseline = policy()
        ui.open()
        withCameraDenied(baseline) { unchanged ->
            // Start with a blank camera; supply real frames only after the second scan opens.
            ui.scan(requestGrant = true)
            ui.cancel()
            unchanged()
            ui.scan(requestGrant = false)
            fixture.control("import-camera-ready")
            saveAndEnable(baseline, unchanged)
        }
    }

    private fun withCameraDenied(baseline: LocalNetworkAccess, block: (() -> Unit) -> Unit) {
        check(baseline.homeTunnels.isEmpty()) { "Stage an empty Home policy" }
        val entries = audit.vaultEntries()
        val unchanged = { checkUnchanged(baseline, entries) }
        ui.denyFirstScan()
        unchanged()
        block(unchanged)
    }

    private fun saveAndEnable(baseline: LocalNetworkAccess, unchanged: () -> Unit) {
        ui.preview(audit.config)
        unchanged()
        ui.selectRoute(audit.config)
        ui.save()
        val saved = checkNotNull(policy { it.homeTunnels.size == 1 }.homeTunnels.singleOrNull())
        check(!saved.enabled) { "Import enabled the Home tunnel before consent" }
        check(policy() == baseline.copy(homeTunnels = listOf(saved))) {
            "Save changed unrelated policy"
        }
        audit.verifySaved(saved)
        ui.status(audit.config, connected = false)
        fixture.control("import-enable-ready")
        val enableTime = Instant.now().truncatedTo(ChronoUnit.SECONDS)
        ui.enable()
        val enabled = saved.copy(enabled = true)
        policy { it == baseline.copy(homeTunnels = listOf(enabled)) }
        val handshake = handshake { it >= enableTime }
        ui.status(audit.config, connected = true)
        audit.saveCheckpoint(audit.verifySaved(enabled), handshake)
        fixture.mark("import-initial-handshake")
    }

    private fun resumed(profile: HomeTunnel, token: String) {
        check(profile.enabled) { "Home tunnel was not persisted as enabled" }
        val old = audit.oldHandshake(token, audit.verifySaved(profile))
        handshake { it > old }
        ui.status(audit.config, connected = true)
        fixture.mark("import-restart-handshake")
        fixture.mark("import-secrets-audited")
    }

    private fun previewThenCancel(unchanged: () -> Unit, input: () -> Unit) {
        input()
        ui.preview(audit.config)
        unchanged()
        ui.cancel()
        unchanged()
    }

    private fun checkUnchanged(before: LocalNetworkAccess, entries: Set<String>) {
        check(policy() == before) { "A denied or unconfirmed import changed the policy" }
        check(audit.vaultEntries() == entries) {
            "A denied or unconfirmed import changed the vault"
        }
    }

    private fun policy(predicate: (LocalNetworkAccess) -> Boolean = { true }): LocalNetworkAccess =
        runBlocking {
            withTimeout(30_000) {
                repository.settingsUpdates.mapNotNull { it?.localNetworkAccess }.first(predicate)
            }
        }

    private fun handshake(predicate: (Instant) -> Boolean): Instant = runBlocking {
        withTimeout(90_000) {
            repository.homeTunnelStatus
                .filterNotNull()
                .mapNotNull { (it.state as? HomeTunnelState.Connected)?.lastHandshake }
                .first(predicate)
        }
    }
}
