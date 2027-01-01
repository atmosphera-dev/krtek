package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelStore
import app.cash.turbine.test
import arrow.core.Either
import arrow.core.left
import arrow.core.right
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkObject
import io.mockk.unmockkObject
import io.mockk.verify
import java.io.InputStream
import java.util.UUID
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.model.DeleteHomeTunnelError
import net.mullvad.mullvadvpn.lib.model.GroupNetwork
import net.mullvad.mullvadvpn.lib.model.HomeConditionGroup
import net.mullvad.mullvadvpn.lib.model.HomeConditionMode
import net.mullvad.mullvadvpn.lib.model.HomeConditions
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalNetworkStatus
import net.mullvad.mullvadvpn.lib.model.PrepareError
import net.mullvad.mullvadvpn.lib.model.Prepared
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import net.mullvad.mullvadvpn.lib.model.Settings
import net.mullvad.mullvadvpn.lib.model.SplitDnsDomain
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SsidIdentity
import net.mullvad.mullvadvpn.lib.repository.ConnectionProxy
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class HomeTunnelSettingsViewModelTest {
    private val routes = listOf("10.0.0.0/24", "fd00::/64")
    private val profile =
        HomeTunnel(
            id = UUID.randomUUID(),
            enabled = false,
            routedPrefixes = routes,
            peer = HomeTunnel.Peer(routes, "home.example", 51820, List(32) { 1.toByte() }, 25),
            network = HomeTunnel.Network(listOf("10.0.0.2/24"), 1280, listOf("10.0.0.1")),
            secretRef = UUID.randomUUID(),
        )
    private val policy = LocalNetworkAccess(enabled = true, homeTunnels = listOf(profile))
    private val preview =
        HomeImportPreview(
            draft = HomeImportDraft("preview-handle"),
            routedPrefixes = routes,
            peer = HomeImportPreview.Peer(routes, "home.example", 51820, 25),
            network =
                HomeImportPreview.Network(
                    listOf("10.0.0.2/24"),
                    1280,
                    listOf("10.0.0.1"),
                    emptyList(),
                ),
            amneziaWg = false,
            ignored = emptyList(),
        )
    private val settings = MutableStateFlow<Settings?>(null)
    private val status = MutableStateFlow<LocalNetworkStatus?>(null)
    private val repository =
        mockk<SettingsRepository> {
            every { settingsUpdates } returns settings
            every { localNetworkStatus } returns status
            every { homeTunnelStatus } returns MutableStateFlow(null)
            coEvery { observeLocalNetworkForEditor() } coAnswers { awaitCancellation() }
        }
    private val saved = SavedStateHandle()
    private val connection = mockk<ConnectionProxy> { every { prepare() } returns Prepared.right() }
    private val consent = PrepareError.NotPrepared(mockk())
    private val store = ViewModelStore()
    private lateinit var viewModel: LocalNetworkSharingViewModel

    @BeforeEach
    fun setup() {
        publish(policy)
        coEvery { repository.cancelHomeImport(preview.draft) } returns Unit.right()
        viewModel = LocalNetworkSharingViewModel(false, repository, saved, connection)
        store.put("home-settings", viewModel)
    }

    @AfterEach fun tearDown() = store.clear()

    private fun publish(value: LocalNetworkAccess) {
        settings.value = mockk {
            every { allowLan } returns false
            every { localNetworkAccess } returns value
        }
    }

    private fun state() = (viewModel.uiState.value as Lc.Content).value

    private fun action(action: HomeTunnelAction) = viewModel.onHomeTunnel(action)

    private fun consentPrompt(effect: LocalNetworkSharingSideEffect): PrepareError.NotPrepared =
        assertIs<PrepareError.NotPrepared>(
            assertIs<LocalNetworkSharingSideEffect.NotPrepared>(effect).error
        )

    private suspend fun launchHomeConsent() {
        viewModel.uiSideEffect.test {
            action(HomeTunnelAction.Enabled(profile, true))
            assertTrue(viewModel.markVpnPermissionLaunched(consentPrompt(awaitItem())))
        }
    }

    private fun TestScope.beginOrNull(mode: HomeImportMode): UUID? {
        action(HomeTunnelAction.BeginImport(mode))
        runCurrent()
        return (state().homeEditor as? HomeTunnelEditor.Import)?.requestId
    }

    private fun TestScope.begin(mode: HomeImportMode) = assertNotNull(beginOrNull(mode))

    private fun importEditor() = assertIs<HomeTunnelEditor.Import>(state().homeEditor)

    private fun routesEditor() = assertIs<HomeTunnelEditor.Routes>(state().homeEditor)

    @Test
    fun `ensure prepared Home enable persists without Mullvad`() = runTest {
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            action(HomeTunnelAction.Enabled(profile, true))
            runCurrent()
            coVerify(exactly = 1) {
                repository.setLocalNetworkAccess(
                    policy.copy(homeTunnels = listOf(profile.copy(enabled = true))),
                    policy,
                )
            }
            coVerify(exactly = 0) { connection.connect() }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should save route through Mullvad against the displayed policy and await readback`() =
        runTest {
            val next = policy.copy(homeTunnels = listOf(profile.copy(routeThroughMullvad = true)))
            coEvery { repository.setLocalNetworkAccess(next, policy) } returns Unit.right()
            viewModel.uiState.test {
                awaitItem()
                action(HomeTunnelAction.RouteThroughMullvad(policy, true))
                runCurrent()
                coVerify(exactly = 1) { repository.setLocalNetworkAccess(next, policy) }
                assertEquals(policy, state().policy)
                publish(next)
                runCurrent()
                assertEquals(next, state().policy)
                action(HomeTunnelAction.RouteThroughMullvad(policy, false))
                runCurrent()
                assertEquals(R.string.local_access_conflict, state().error)
                coVerify(exactly = 1) { repository.setLocalNetworkAccess(any(), any()) }
                coVerify(exactly = 0) { connection.connect() }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure Home grant continues exact policy and consumes result once`() = runTest {
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        every { connection.prepare() } returns consent.left()
        viewModel.uiState.test {
            awaitItem()
            launchHomeConsent()
            runCurrent()
            assertTrue(state().saving)
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            every { connection.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 1) {
                repository.setLocalNetworkAccess(
                    policy.copy(homeTunnels = listOf(profile.copy(enabled = true))),
                    policy,
                )
            }
            coVerify(exactly = 0) { connection.connect() }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure Home denial keeps policy and emits denial`() = runTest {
        every { connection.prepare() } returns consent.left()
        viewModel.uiState.test {
            awaitItem()
            viewModel.uiSideEffect.test {
                action(HomeTunnelAction.Enabled(profile, true))
                assertTrue(viewModel.markVpnPermissionLaunched(consentPrompt(awaitItem())))
                viewModel.createVpnProfileResult(false)
                assertEquals(LocalNetworkSharingSideEffect.PermissionDenied, awaitItem())
                coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
                coVerify(exactly = 0) { connection.connect() }
            }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure Home grant rejects changed whole policy and retains error`() = runTest {
        every { connection.prepare() } returns consent.left()
        viewModel.uiState.test {
            awaitItem()
            launchHomeConsent()
            runCurrent()
            publish(policy.copy(enabled = false))
            every { connection.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            assertEquals(R.string.local_access_conflict, state().error)
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            coVerify(exactly = 0) { connection.connect() }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure Home off retires old grant and rejects replacement enable until drained`() =
        runTest {
            every { connection.prepare() } returns consent.left()
            viewModel.uiState.test {
                awaitItem()
                launchHomeConsent()
                runCurrent()
                action(HomeTunnelAction.Enabled(profile, false))
                action(HomeTunnelAction.Enabled(profile, true))
                every { connection.prepare() } returns Prepared.right()
                viewModel.createVpnProfileResult(true)
                runCurrent()
                coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
                coVerify(exactly = 0) { connection.connect() }
                coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
                action(HomeTunnelAction.Enabled(profile, true))
                runCurrent()
                coVerify(exactly = 1) { repository.setLocalNetworkAccess(any(), policy) }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure teardown retires Settings consent owner`() = runTest {
        every { connection.prepare() } returns consent.left()
        viewModel.uiState.test {
            awaitItem()
            launchHomeConsent()
            runCurrent()
            store.clear()
            every { connection.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            coVerify(exactly = 0) { connection.connect() }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure another always on VPN prevents Home without retaining busy state`() = runTest {
        every { connection.prepare() } returns PrepareError.OtherLegacyAlwaysOnVpn.left()
        viewModel.uiState.test {
            awaitItem()
            viewModel.uiSideEffect.test {
                action(HomeTunnelAction.Enabled(profile, true))
                assertEquals(
                    LocalNetworkSharingSideEffect.NotPrepared(PrepareError.OtherLegacyAlwaysOnVpn),
                    awaitItem(),
                )
            }
            runCurrent()
            assertFalse(state().saving)
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            coVerify(exactly = 0) { connection.connect() }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure Home disable skips permission and preserves save errors`() = runTest {
        val enabled = profile.copy(enabled = true)
        val expected = policy.copy(homeTunnels = listOf(enabled))
        publish(expected)
        coEvery { repository.setLocalNetworkAccess(policy, expected) } returns
            SetLocalNetworkAccessError.Conflict.left()
        viewModel.uiState.test {
            awaitItem()
            action(HomeTunnelAction.Enabled(enabled, false))
            runCurrent()
            assertEquals(R.string.local_access_conflict, state().error)
            coVerify(exactly = 1) { repository.setLocalNetworkAccess(policy, expected) }
            verify(exactly = 0) { connection.prepare() }
            coVerify(exactly = 0) { connection.connect() }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure failed consent launch releases Settings busy slot`() = runTest {
        every { connection.prepare() } returns consent.left()
        viewModel.uiState.test {
            awaitItem()
            launchHomeConsent()
            runCurrent()
            viewModel.vpnPermissionLaunchFailed()
            runCurrent()
            assertFalse(state().saving)
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure Home enable uses the policy checked after consent even if another field changes`() =
        runTest {
            val successor = policy.copy(skipLocalRulesForExcludedApps = false)
            val checked = MutableStateFlow(settings.value)
            var publishOnCheckedRead = false
            every { repository.settingsUpdates } answers
                {
                    if (publishOnCheckedRead) {
                        publishOnCheckedRead = false
                        publish(successor)
                        checked
                    } else {
                        settings
                    }
                }
            coEvery { repository.setLocalNetworkAccess(any(), any()) } coAnswers
                {
                    if (secondArg<LocalNetworkAccess>() == settings.value?.localNetworkAccess) {
                        Unit.right()
                    } else {
                        SetLocalNetworkAccessError.Conflict.left()
                    }
                }
            every { connection.prepare() } returns consent.left()
            viewModel.uiState.test {
                awaitItem()
                launchHomeConsent()
                runCurrent()
                every { connection.prepare() } answers
                    {
                        publishOnCheckedRead = true
                        Prepared.right()
                    }
                viewModel.createVpnProfileResult(true)
                runCurrent()
                coVerify(exactly = 1) {
                    repository.setLocalNetworkAccess(
                        policy.copy(homeTunnels = listOf(profile.copy(enabled = true))),
                        policy,
                    )
                }
                assertEquals(successor, state().policy)
                assertEquals(R.string.local_access_conflict, state().error)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure Settings retries when Home consent effect never launches`() = runTest {
        every { connection.prepare() } returns consent.left()
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            lateinit var stale: PrepareError.NotPrepared
            viewModel.uiSideEffect.test {
                action(HomeTunnelAction.Enabled(profile, true))
                stale = consentPrompt(awaitItem())
            }
            runCurrent()
            assertFalse(state().saving)
            viewModel.uiSideEffect.test {
                action(HomeTunnelAction.Enabled(profile, true))
                val retry = consentPrompt(awaitItem())
                assertFalse(viewModel.markVpnPermissionLaunched(stale))
                assertTrue(viewModel.markVpnPermissionLaunched(retry))
            }
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            every { connection.prepare() } returns Prepared.right()
            viewModel.createVpnProfileResult(true)
            runCurrent()
            coVerify(exactly = 1) { repository.setLocalNetworkAccess(any(), policy) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should serialize delete and let persisted settings remove Home`() = runTest {
        val completed = CompletableDeferred<Unit>()
        coEvery { repository.deleteHomeTunnel(policy) } coAnswers
            {
                completed.await()
                Unit.right()
            }
        viewModel.uiState.test {
            awaitItem()
            action(HomeTunnelAction.Delete(policy))
            action(HomeTunnelAction.Delete(policy))
            viewModel.setPolicyEnabled(false)
            runCurrent()
            assertTrue(state().saving)
            assertEquals(policy, state().policy)
            coVerify(exactly = 1) { repository.deleteHomeTunnel(policy) }
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }

            completed.complete(Unit)
            runCurrent()
            assertFalse(state().saving)
            assertEquals(policy, state().policy)
            val persisted = policy.copy(homeTunnels = emptyList())
            publish(persisted)
            runCurrent()
            assertEquals(persisted, state().policy)
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should reject stale deletion and surface the daemon split DNS refusal`() = runTest {
        val current = policy.copy(enabled = !policy.enabled)
        coEvery { repository.deleteHomeTunnel(current) } returns
            DeleteHomeTunnelError.InUseBySplitDns.left()
        viewModel.uiState.test {
            awaitItem()
            publish(current)
            action(HomeTunnelAction.Delete(policy))
            runCurrent()
            assertEquals(R.string.home_tunnel_delete_conflict, state().error)
            coVerify(exactly = 0) { repository.deleteHomeTunnel(any()) }

            action(HomeTunnelAction.Delete(current))
            runCurrent()
            assertEquals(R.string.home_tunnel_delete_split_dns, state().error)
            assertEquals(current, state().policy)
            assertFalse(state().saving)
            coVerify(exactly = 1) { repository.deleteHomeTunnel(current) }
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should save pasted config only after review and allow clearing routes`() = runTest {
        coEvery { repository.previewHomeImport("fixture") } returns preview.right()
        coEvery { repository.confirmHomeImport(any()) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            val before = saved.keys()
            val request = begin(HomeImportMode.Paste)
            action(HomeTunnelAction.ConfirmImport(request))
            action(HomeTunnelAction.PreviewText(request, "fixture"))
            runCurrent()
            assertEquals(preview, importEditor().preview)
            assertEquals(routes, importEditor().routedPrefixes)
            assertEquals(before, saved.keys())
            coVerify(exactly = 0) { repository.confirmHomeImport(any()) }

            action(HomeTunnelAction.UpdateRoutes(emptyList()))
            action(HomeTunnelAction.ConfirmImport(request))
            runCurrent()
            assertNull(state().homeEditor)
            coVerify(exactly = 1) {
                repository.confirmHomeImport(HomeImportConfirmation(preview.draft, emptyList()))
            }
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should send valid opted-in DNS only in the WireGuard import confirmation`() = runTest {
        publish(policy.copy(supportsSplitDnsPathModes = true))
        coEvery { repository.previewHomeImport("fixture") } returns preview.right()
        coEvery { repository.confirmHomeImport(any()) } returns Unit.right()
        mockkObject(SplitDnsDomain)
        try {
            every { SplitDnsDomain.normalize("home") } returns "home."
            viewModel.uiState.test {
                awaitItem()
                val request = begin(HomeImportMode.Paste)
                action(HomeTunnelAction.PreviewText(request, "fixture"))
                runCurrent()
                action(HomeTunnelAction.UseSplitDns(request, true))
                runCurrent()
                assertEquals("10.0.0.1", importEditor().splitDns?.homeResolver)
                assertFalse(
                    canSaveHomeImport(importEditor(), policy.copy(supportsSplitDnsPathModes = true))
                )
                action(HomeTunnelAction.ConfirmImport(request))
                runCurrent()
                coVerify(exactly = 0) { repository.confirmHomeImport(any()) }
                action(
                    HomeTunnelAction.EditSplitDns(request) {
                        it.copy(domains = listOf(SplitDnsDomainDraft("row", "home")))
                    }
                )
                action(HomeTunnelAction.UseSplitDns(request, false))
                runCurrent()
                assertFalse(importEditor().useSplitDns)
                action(HomeTunnelAction.UseSplitDns(request, true))
                runCurrent()
                assertEquals("home", importEditor().splitDns?.domains?.single()?.text)
                action(HomeTunnelAction.ConfirmImport(request))
                runCurrent()
                coVerify(exactly = 1) {
                    repository.confirmHomeImport(
                        match {
                            it.draft == preview.draft &&
                                it.splitDns?.pathMode == SplitDnsPathMode.Tunnel &&
                                it.splitDns?.suffixes == listOf("home.") &&
                                it.splitDns?.homeTunnel?.profileId == null
                        }
                    )
                }
                coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
                cancelAndIgnoreRemainingEvents()
            }
        } finally {
            unmockkObject(SplitDnsDomain)
        }
    }

    @Test
    fun `should preview decoded QR text and ignore delivery after cancellation`() = runTest {
        val text = "[Interface]\n[Peer]\n"
        val size = 256
        val stride = size + 8
        val code =
            com.google.zxing.qrcode
                .QRCodeWriter()
                .encode(text, com.google.zxing.BarcodeFormat.QR_CODE, size, size)
        val luma =
            ByteArray(stride * size) { pixel ->
                val x = pixel % stride
                if (x < size && code[x, pixel / stride]) 0 else -1
            }
        val decoded = HomeQrDecoder().decode(java.nio.ByteBuffer.wrap(luma), stride, size, size)
        assertEquals(text, decoded)
        coEvery { repository.previewHomeImport(text) } returns preview.right()
        viewModel.uiState.test {
            awaitItem()
            val cancelled = begin(HomeImportMode.Scan)
            action(HomeTunnelAction.CancelImport(cancelled))
            val active = begin(HomeImportMode.Scan)
            action(HomeTunnelAction.ScannedCode(cancelled, checkNotNull(decoded)))
            assertNull(importEditor().preview)
            action(HomeTunnelAction.ScannedCode(active, checkNotNull(decoded)))
            runCurrent()
            assertEquals(preview, importEditor().preview)
            action(HomeTunnelAction.CancelImport(active))
            runCurrent()
            assertNull(state().homeEditor)
            coVerify(exactly = 1) { repository.previewHomeImport(text) }
            coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
            coVerify(exactly = 0) { repository.confirmHomeImport(any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should collect a series of QR codes and review its link`() = runTest {
        val other = amneziaSeries(payload(3000, seed = 1))
        val payload = payload(1500, seed = 2)
        val codes = amneziaSeries(payload)
        val received = CompletableDeferred<Either<HomeImportError, HomeImportPreview>>()
        coEvery { repository.previewHomeImport(any<String>()) } coAnswers { received.await() }
        viewModel.uiState.test {
            awaitItem()
            val before = saved.keys()
            val request = begin(HomeImportMode.Scan)
            val texts = mutableListOf(importEditor().englishScanText())
            for (code in listOf(other[0], other[0], other[2], codes[1], codes[1], codes[0])) {
                coVerify(exactly = 0) { repository.previewHomeImport(any<String>()) }
                action(HomeTunnelAction.ScannedCode(request, code))
                runCurrent()
                texts += importEditor().englishScanText()
            }
            assertEquals(
                listOf(
                    "Point the camera at a WireGuard or Amnezia QR code.",
                    "Scanned 1 of 4. Hold still for the next code.",
                    "Scanned 1 of 4. Hold still for the next code.",
                    "Scanned 2 of 4. Hold still for the next code.",
                    "This is a different link. Scanned 1 of 2. Hold still for the next code.",
                    "This is a different link. Scanned 1 of 2. Hold still for the next code.",
                    "Scanned 2 of 2. Reading configuration...",
                ),
                texts,
            )
            // The camera may deliver once more before it stops.
            action(HomeTunnelAction.ScannedCode(request, codes[0]))
            received.complete(preview.right())
            runCurrent()
            assertEquals(preview, importEditor().preview)
            assertEquals(before, saved.keys())
            coVerify(exactly = 1) { repository.previewHomeImport(vpnLink(payload)) }
            coVerify(exactly = 1) { repository.previewHomeImport(any<String>()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should stop at a damaged QR code and forget the series when leaving`() = runTest {
        val codes = amneziaSeries(payload(1500))
        val damaged = codes[1].dropLast(4)
        viewModel.uiState.test {
            awaitItem()
            val first = begin(HomeImportMode.Scan)
            action(HomeTunnelAction.ScannedCode(first, codes[0]))
            action(HomeTunnelAction.ScannedCode(first, damaged))
            action(HomeTunnelAction.ScannedCode(first, codes[1]))
            runCurrent()
            assertEquals(HomeImportError.LinkDamaged, importEditor().failure)
            assertNull(importEditor().scan)
            action(HomeTunnelAction.CancelImport(first))

            val second = begin(HomeImportMode.Scan)
            action(HomeTunnelAction.ScannedCode(second, codes[0]))
            action(HomeTunnelAction.CancelImport(second))
            val third = begin(HomeImportMode.Scan)
            action(HomeTunnelAction.ScannedCode(third, codes[1]))
            runCurrent()
            assertEquals(HomeScanProgress(1, 2), importEditor().scan)
            coVerify(exactly = 0) { repository.previewHomeImport(any<String>()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should import a single QR code at once in the middle of a series`() = runTest {
        val received = CompletableDeferred<Either<HomeImportError, HomeImportPreview>>()
        coEvery { repository.previewHomeImport("fixture") } coAnswers { received.await() }
        viewModel.uiState.test {
            awaitItem()
            val request = begin(HomeImportMode.Scan)
            action(HomeTunnelAction.ScannedCode(request, amneziaSeries(payload(1500))[0]))
            action(HomeTunnelAction.ScannedCode(request, "fixture"))
            runCurrent()
            assertEquals("Reading configuration...", importEditor().englishScanText())
            received.complete(HomeImportError.InvalidInput.left())
            runCurrent()
            assertEquals(HomeImportError.InvalidInput, importEditor().failure)
            action(HomeTunnelAction.ScannedCode(request, "fixture"))
            runCurrent()
            coVerify(exactly = 1) { repository.previewHomeImport("fixture") }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should bind the document callback and cancel the exact reviewed handle`() = runTest {
        val open: () -> InputStream? = { error("The view model does not open the document") }
        coEvery { repository.previewHomeImport(open) } returns preview.right()
        viewModel.uiState.test {
            awaitItem()
            val retired = begin(HomeImportMode.Document)
            action(HomeTunnelAction.CancelImport(retired))
            val current = begin(HomeImportMode.Document)
            action(HomeTunnelAction.PreviewDocument(retired, open))
            action(HomeTunnelAction.PreviewText(current, "wrong mode"))
            runCurrent()
            assertNull(importEditor().preview)
            coVerify(exactly = 0) { repository.previewHomeImport(open) }
            coVerify(exactly = 0) { repository.previewHomeImport(any<String>()) }

            action(HomeTunnelAction.PreviewDocument(current, open))
            runCurrent()
            assertEquals(preview, importEditor().preview)
            action(HomeTunnelAction.CancelImport(current))
            runCurrent()
            assertNull(state().homeEditor)
            coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
            coVerify(exactly = 0) { repository.confirmHomeImport(any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should expose manual import errors and preserve invalid routes for retry`() = runTest {
        val manual =
            HomeImportSource.Manual(
                HomeImportSource.Manual.Local("fixture-key", "10.0.0.2/24"),
                HomeImportSource.Manual.Peer("fixture-peer", "10.0.0.0/24", "home.example:51820"),
            )
        coEvery { repository.previewHomeImport(manual) } returnsMany
            listOf(HomeImportError.InvalidInput.left(), preview.right())
        coEvery { repository.confirmHomeImport(any()) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            val request = begin(HomeImportMode.Manual)
            action(HomeTunnelAction.PreviewManual(request, manual))
            runCurrent()
            assertNull(importEditor().preview)
            assertEquals(HomeImportError.InvalidInput, importEditor().failure)
            action(HomeTunnelAction.PreviewManual(request, manual))
            runCurrent()
            assertEquals(preview, importEditor().preview)
            assertNull(importEditor().failure)

            action(HomeTunnelAction.UpdateRoutes(listOf("invalid")))
            action(HomeTunnelAction.ConfirmImport(request))
            runCurrent()
            assertEquals(R.string.home_tunnel_range_invalid, state().error)
            coVerify(exactly = 0) { repository.confirmHomeImport(any()) }
            assertEquals(listOf("invalid"), importEditor().routedPrefixes)
            action(HomeTunnelAction.UpdateRoutes(routes))
            action(HomeTunnelAction.ConfirmImport(request))
            runCurrent()
            assertNull(state().homeEditor)
            coVerify(exactly = 1) {
                repository.confirmHomeImport(HomeImportConfirmation(preview.draft))
            }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should keep the reason of a refused import until the next attempt`() = runTest {
        val refusals = listOf(HomeImportError.AdminLink, HomeImportError.InvalidSetting("Jc"))
        coEvery { repository.previewHomeImport("synthetic link") } returnsMany
            refusals.map { it.left() } + preview.right()
        viewModel.uiState.test {
            awaitItem()
            val request = begin(HomeImportMode.Paste)
            for (refusal in refusals) {
                action(HomeTunnelAction.PreviewText(request, "synthetic link"))
                runCurrent()
                assertEquals(refusal, importEditor().failure)
                assertNull(importEditor().preview)
            }
            action(HomeTunnelAction.PreviewText(request, "synthetic link"))
            runCurrent()
            assertNull(importEditor().failure)
            assertEquals(preview, importEditor().preview)
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should save only the proposed range edited by the user for a default route profile`() =
        runTest {
            val defaultOnly =
                preview.copy(
                    routedPrefixes = emptyList(),
                    peer = preview.peer.copy(allowedIps = listOf("0.0.0.0/0")),
                )
            val edited = listOf("10.0.1.0/24", "2001:db8::/64")
            coEvery { repository.previewHomeImport("synthetic config") } returns defaultOnly.right()
            coEvery {
                repository.confirmHomeImport(HomeImportConfirmation(defaultOnly.draft, edited))
            } returns Unit.right()
            viewModel.uiState.test {
                awaitItem()
                val request = begin(HomeImportMode.Paste)
                action(HomeTunnelAction.PreviewText(request, "synthetic config"))
                runCurrent()
                assertEquals(listOf("10.0.0.0/24"), importEditor().routedPrefixes)
                action(HomeTunnelAction.UpdateRoutes(edited))
                action(HomeTunnelAction.ConfirmImport(request))
                runCurrent()
                assertNull(state().homeEditor)
                coVerify(exactly = 1) {
                    repository.confirmHomeImport(HomeImportConfirmation(defaultOnly.draft, edited))
                }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure cancelled document releases editor and save slot for policy changes and another import`() =
        runTest {
            val pending = CompletableDeferred<HomeImportPreview>()
            val cancelled = CompletableDeferred<Unit>()
            val open: () -> InputStream? = { error("Repository owns acquisition") }
            coEvery { repository.previewHomeImport(open) } coAnswers
                {
                    try {
                        pending.await().right()
                    } finally {
                        cancelled.complete(Unit)
                    }
                }
            coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
            coEvery { repository.previewHomeImport("next") } returns preview.right()
            viewModel.uiState.test {
                awaitItem()
                val request = begin(HomeImportMode.Document)
                action(HomeTunnelAction.PreviewDocument(request, open))
                action(HomeTunnelAction.PreviewDocument(request, open))
                runCurrent()
                assertTrue(importEditor().previewLoading)
                assertFalse(state().saving)
                action(HomeTunnelAction.CancelImport(request))
                viewModel.setPolicyEnabled(false)
                runCurrent()
                assertTrue(cancelled.isCompleted)
                coVerify(exactly = 1) { repository.previewHomeImport(open) }
                coVerify(exactly = 1) {
                    repository.setLocalNetworkAccess(policy.copy(enabled = false), policy)
                }
                val next = begin(HomeImportMode.Paste)
                action(HomeTunnelAction.PreviewText(next, "next"))
                runCurrent()
                assertEquals(preview, importEditor().preview)
                assertFalse(state().saving)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure late cancelled request cannot clear newer loading state or publish its error`() =
        runTest {
            lateinit var late: Continuation<Either<HomeImportError, HomeImportPreview>>
            val next = CompletableDeferred<HomeImportPreview>()
            coEvery { repository.previewHomeImport("old") } coAnswers
                {
                    suspendCoroutine { late = it }
                }
            coEvery { repository.previewHomeImport("next") } coAnswers { next.await().right() }
            viewModel.uiState.test {
                awaitItem()
                val old = begin(HomeImportMode.Paste)
                action(HomeTunnelAction.PreviewText(old, "old"))
                runCurrent()
                action(HomeTunnelAction.CancelImport(old))
                val current = begin(HomeImportMode.Paste)
                action(HomeTunnelAction.PreviewText(current, "next"))
                runCurrent()
                late.resume(HomeImportError.InvalidInput.left())
                runCurrent()
                assertEquals(current, importEditor().requestId)
                assertTrue(importEditor().previewLoading)
                assertNull(importEditor().failure)
                next.complete(preview)
                runCurrent()
                assertEquals(preview, importEditor().preview)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure late draft is released without replacing a newer import`() = runTest {
        lateinit var late: Continuation<Either<HomeImportError, HomeImportPreview>>
        val newer = preview.copy(draft = HomeImportDraft("newer"))
        coEvery { repository.previewHomeImport("old") } coAnswers { suspendCoroutine { late = it } }
        coEvery { repository.previewHomeImport("newer") } returns newer.right()
        coEvery { repository.cancelHomeImport(newer.draft) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            val old = begin(HomeImportMode.Paste)
            action(HomeTunnelAction.PreviewText(old, "old"))
            runCurrent()
            action(HomeTunnelAction.CancelImport(old))
            val current = begin(HomeImportMode.Paste)
            action(HomeTunnelAction.PreviewText(current, "newer"))
            runCurrent()
            late.resume(preview.right())
            runCurrent()
            assertEquals(current, importEditor().requestId)
            assertEquals(newer, importEditor().preview)
            assertFalse(importEditor().previewLoading)
            coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
            coVerify(exactly = 0) { repository.cancelHomeImport(newer.draft) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure clear retires editor without cancelling a confirmed save or reviving its failure`() =
        runTest {
            val editor = MutableStateFlow<HomeTunnelEditor?>(null)
            val saving = MutableStateFlow(false)
            val error = MutableStateFlow<Int?>(null)
            val changes =
                LocalPolicyChanges(repository, backgroundScope, saving, error) {
                    editor.value != null
                }
            val imports =
                HomeImportSettings(repository, backgroundScope, saving, error, editor, changes)
            val confirmed = CompletableDeferred<Unit>()
            val events = mutableListOf<String>()
            coEvery { repository.previewHomeImport("fixture") } returns preview.right()
            coEvery { repository.confirmHomeImport(any()) } coAnswers
                {
                    events += "confirm-start"
                    confirmed.await()
                    events += "confirm-complete"
                    HomeImportError.PolicyChanged.left()
                }
            coEvery { repository.cancelHomeImport(preview.draft) } coAnswers
                {
                    events += "cancel"
                    Unit.right()
                }
            imports.begin(HomeImportMode.Paste)
            val request = assertIs<HomeTunnelEditor.Import>(editor.value).requestId
            imports.handle(HomeTunnelAction.PreviewText(request, "fixture"))
            runCurrent()
            imports.handle(HomeTunnelAction.ConfirmImport(request))
            runCurrent()
            assertTrue(saving.value)
            imports.handle(HomeTunnelAction.CancelImport(request))
            assertNotNull(editor.value)
            imports.clear()
            assertNull(editor.value)
            assertTrue(saving.value)
            runCurrent()
            assertEquals(listOf("confirm-start"), events)
            coVerify(exactly = 0) { repository.cancelHomeImport(any()) }
            confirmed.complete(Unit)
            runCurrent()
            assertEquals(listOf("confirm-start", "confirm-complete", "cancel"), events)
            assertFalse(saving.value)
            assertNull(editor.value)
            coVerify(exactly = 1) {
                repository.confirmHomeImport(HomeImportConfirmation(preview.draft))
            }
            coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
        }

    @Test
    fun `ensure clear before scheduled confirmation starts waits for its RPC completion`() =
        runTest {
            val fixture = confirmationEditor()
            val confirmed = CompletableDeferred<Unit>()
            val events = mutableListOf<String>()
            coEvery { repository.confirmHomeImport(any()) } coAnswers
                {
                    events += "confirm-start"
                    confirmed.await()
                    events += "confirm-complete"
                    Unit.right()
                }
            coEvery { repository.cancelHomeImport(preview.draft) } coAnswers
                {
                    events += "cancel"
                    Unit.right()
                }
            fixture.imports.handle(HomeTunnelAction.ConfirmImport(fixture.request))
            fixture.imports.clear()
            assertNull(fixture.editor.value)
            assertTrue(events.isEmpty())
            coVerify(exactly = 0) { repository.cancelHomeImport(any()) }
            runCurrent()
            assertEquals(listOf("confirm-start"), events)
            coVerify(exactly = 0) { repository.cancelHomeImport(any()) }
            confirmed.complete(Unit)
            runCurrent()
            assertEquals(listOf("confirm-start", "confirm-complete", "cancel"), events)
            assertFalse(fixture.saving.value)
            assertNull(fixture.editor.value)
            coVerify(exactly = 1) {
                repository.confirmHomeImport(HomeImportConfirmation(preview.draft))
            }
            coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
        }

    @Test
    fun `ensure clear after confirmation failure releases the exact draft immediately`() = runTest {
        val fixture = confirmationEditor()
        val events = mutableListOf<String>()
        coEvery { repository.confirmHomeImport(any()) } coAnswers
            {
                events += "confirm-failed"
                HomeImportError.PolicyChanged.left()
            }
        coEvery { repository.cancelHomeImport(preview.draft) } coAnswers
            {
                events += "cancel"
                Unit.right()
            }
        fixture.imports.handle(HomeTunnelAction.ConfirmImport(fixture.request))
        runCurrent()
        assertEquals(
            HomeImportError.PolicyChanged,
            assertIs<HomeTunnelEditor.Import>(fixture.editor.value).failure,
        )
        assertFalse(fixture.saving.value)
        coVerify(exactly = 0) { repository.cancelHomeImport(any()) }
        fixture.imports.clear()
        assertEquals(listOf("confirm-failed", "cancel"), events)
        assertNull(fixture.editor.value)
        coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
    }

    @Test
    fun `ensure owner cancellation before confirmation starts still releases the draft`() =
        runTest {
            assertCancelledConfirmationCleanup(started = false)
        }

    @Test
    fun `ensure owner cancellation during confirmation joins its unwind before cleanup`() =
        runTest {
            assertCancelledConfirmationCleanup(started = true)
        }

    private fun TestScope.assertCancelledConfirmationCleanup(started: Boolean) {
        val owner = Job(backgroundScope.coroutineContext[Job])
        val fixture = confirmationEditor(CoroutineScope(backgroundScope.coroutineContext + owner))
        val events = mutableListOf<String>()
        coEvery { repository.confirmHomeImport(any()) } coAnswers
            {
                events += "confirm-start"
                try {
                    awaitCancellation()
                } finally {
                    events += "confirm-cancelled"
                }
            }
        coEvery { repository.cancelHomeImport(preview.draft) } coAnswers
            {
                events += "cancel"
                Unit.right()
            }
        fixture.imports.handle(HomeTunnelAction.ConfirmImport(fixture.request))
        if (started) runCurrent()
        owner.cancel()
        fixture.imports.clear()
        coVerify(exactly = 0) { repository.cancelHomeImport(any()) }
        runCurrent()
        assertEquals(
            if (started) listOf("confirm-start", "confirm-cancelled", "cancel")
            else listOf("cancel"),
            events,
        )
        assertTrue(owner.isCompleted)
        assertNull(fixture.editor.value)
        coVerify(exactly = if (started) 1 else 0) { repository.confirmHomeImport(any()) }
        coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
    }

    private data class ConfirmationEditor(
        val imports: HomeImportSettings,
        val request: UUID,
        val editor: MutableStateFlow<HomeTunnelEditor?>,
        val saving: MutableStateFlow<Boolean>,
    )

    private fun TestScope.confirmationEditor(
        owner: CoroutineScope = backgroundScope
    ): ConfirmationEditor {
        val editor = MutableStateFlow<HomeTunnelEditor?>(null)
        val saving = MutableStateFlow(false)
        val error = MutableStateFlow<Int?>(null)
        val changes = LocalPolicyChanges(repository, owner, saving, error) { editor.value != null }
        val imports = HomeImportSettings(repository, owner, saving, error, editor, changes)
        coEvery { repository.previewHomeImport("fixture") } returns preview.right()
        imports.begin(HomeImportMode.Paste)
        val request = assertIs<HomeTunnelEditor.Import>(editor.value).requestId
        imports.handle(HomeTunnelAction.PreviewText(request, "fixture"))
        runCurrent()
        assertEquals(preview, assertIs<HomeTunnelEditor.Import>(editor.value).preview)
        return ConfirmationEditor(imports, request, editor, saving)
    }

    @Test
    fun `ensure save returns its exact operation job and refuses an occupied slot`() = runTest {
        val saving = MutableStateFlow(false)
        val changes =
            LocalPolicyChanges(repository, backgroundScope, saving, MutableStateFlow(null)) {
                false
            }
        val finish = CompletableDeferred<Unit>()
        var operationJob: Job? = null
        val job =
            assertNotNull(
                changes.save {
                    operationJob = currentCoroutineContext()[Job]
                    finish.await()
                }
            )
        assertTrue(saving.value)
        assertNull(changes.save { error("Occupied save must not run") })
        runCurrent()
        assertSame(job, operationJob)
        assertFalse(job.isCompleted)
        finish.complete(Unit)
        runCurrent()
        assertTrue(job.isCompleted)
        assertFalse(saving.value)
    }

    @Test
    fun `should release both ready and late previews on teardown`() = runTest {
        coEvery { repository.previewHomeImport("ready") } returns preview.right()
        viewModel.uiState.test {
            awaitItem()
            val ready = begin(HomeImportMode.Paste)
            action(HomeTunnelAction.PreviewText(ready, "ready"))
            runCurrent()
            store.clear()
            runCurrent()
            cancelAndIgnoreRemainingEvents()
        }
        coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }

        lateinit var pending: Continuation<Either<HomeImportError, HomeImportPreview>>
        // A deliberately non-cooperative repository double exercises the editor's last fence.
        coEvery { repository.previewHomeImport("pending") } coAnswers
            {
                suspendCoroutine { pending = it }
            }
        viewModel = LocalNetworkSharingViewModel(false, repository, SavedStateHandle(), connection)
        store.put("home-settings", viewModel)
        viewModel.uiState.test {
            awaitItem()
            val late = begin(HomeImportMode.Paste)
            action(HomeTunnelAction.PreviewText(late, "pending"))
            runCurrent()
            store.clear()
            pending.resume(preview.right())
            runCurrent()
            cancelAndIgnoreRemainingEvents()
        }
        coVerify(exactly = 2) { repository.cancelHomeImport(preview.draft) }
        coVerify(exactly = 0) { repository.confirmHomeImport(any()) }
    }

    @Test
    fun `should compare the entire snapshot and preserve imported fields on save`() = runTest {
        val enabled = profile.copy(enabled = true)
        val switched = policy.copy(homeTunnels = listOf(enabled))
        val replacementRoutes = routes.reversed()
        val updated =
            switched.copy(homeTunnels = listOf(enabled.copy(routedPrefixes = replacementRoutes)))
        coEvery { repository.setLocalNetworkAccess(switched, policy) } returns Unit.right()
        coEvery { repository.setLocalNetworkAccess(updated, switched) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            action(HomeTunnelAction.Enabled(profile, true))
            runCurrent()
            coVerify(exactly = 1) { repository.setLocalNetworkAccess(switched, policy) }
            cancelAndIgnoreRemainingEvents()
        }
        publish(switched)
        action(HomeTunnelAction.EditRoutes(enabled))
        action(HomeTunnelAction.UpdateRoutes(replacementRoutes))
        action(HomeTunnelAction.SaveRoutes)
        runCurrent()
        coVerify(exactly = 1) { repository.setLocalNetworkAccess(updated, switched) }
    }

    @Test
    fun `should preserve dirty route edits without retargeting to different credentials`() =
        runTest {
            val edits = listOf("fd00::/64")
            val attempted = policy.copy(homeTunnels = listOf(profile.copy(routedPrefixes = edits)))
            coEvery { repository.setLocalNetworkAccess(attempted, policy) } returns
                SetLocalNetworkAccessError.Conflict.left()
            viewModel.uiState.test {
                awaitItem()
                action(HomeTunnelAction.EditRoutes(profile))
                action(HomeTunnelAction.UpdateRoutes(edits))
                action(HomeTunnelAction.SaveRoutes)
                runCurrent()
                assertEquals(edits, routesEditor().routedPrefixes)
                assertTrue(routesEditor().dirty)
                assertEquals(R.string.local_access_conflict, state().error)
                action(HomeTunnelAction.CloseRoutes)
                runCurrent()
                assertTrue(routesEditor().confirmDiscard)
                action(HomeTunnelAction.KeepRoutes)

                publish(
                    policy.copy(homeTunnels = listOf(profile.copy(secretRef = UUID.randomUUID())))
                )
                action(HomeTunnelAction.SaveRoutes)
                runCurrent()
                assertEquals(R.string.local_access_conflict, state().error)
                assertEquals(edits, routesEditor().routedPrefixes)
                coVerify(exactly = 1) { repository.setLocalNetworkAccess(any(), any()) }
                action(HomeTunnelAction.DiscardRoutes)
                runCurrent()
                assertNull(state().homeEditor)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `should save conditions without changing the installed profile or manual switch`() =
        runTest {
            val conditions =
                HomeConditions(
                    true,
                    HomeConditionMode.ConnectOnlyOnMatch,
                    groups = listOf(HomeConditionGroup(GroupNetwork.Any, "10.4.0.0/16")),
                )
            val replacement =
                policy.copy(homeTunnels = listOf(profile.copy(conditions = conditions)))
            coEvery { repository.setLocalNetworkAccess(replacement, policy) } returns Unit.right()
            viewModel.uiState.test {
                awaitItem()
                action(HomeTunnelAction.EditConditions(profile))
                runCurrent()
                coVerify(exactly = 1) { repository.observeLocalNetworkForEditor() }
                action(HomeTunnelAction.UpdateConditions { HomeConditionsDraft.from(conditions) })
                action(HomeTunnelAction.SaveConditions)
                runCurrent()
                coVerify(exactly = 1) { repository.setLocalNetworkAccess(replacement, policy) }
                assertNull(state().homeEditor)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `should remove the last condition group together with its old form`() = runTest {
        val saved =
            HomeConditions(
                enabled = false,
                groups = listOf(HomeConditionGroup(GroupNetwork.Any, "10.4.0.0/16")),
                cidrs = listOf("10.4.0.0/16"),
            )
        val conditional = profile.copy(conditions = saved)
        val expected = policy.copy(homeTunnels = listOf(conditional))
        publish(expected)
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            action(HomeTunnelAction.EditConditions(conditional))
            action(HomeTunnelAction.UpdateConditions { it.withoutGroup(it.groups.single().id) })
            action(HomeTunnelAction.SaveConditions)
            runCurrent()
            val without = conditional.copy(conditions = HomeConditions(enabled = false))
            coVerify(exactly = 1) {
                repository.setLocalNetworkAccess(
                    policy.copy(homeTunnels = listOf(without)),
                    expected,
                )
            }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should only ask before closing when a condition group differs from the saved one`() =
        runTest {
            viewModel.uiState.test {
                awaitItem()
                action(HomeTunnelAction.EditConditions(profile))
                action(HomeTunnelAction.UpdateConditions { it.withGroup(ConditionGroupDraft()) })
                action(HomeTunnelAction.CloseConditions)
                runCurrent()
                val editor = assertIs<HomeTunnelEditor.Conditions>(state().homeEditor)
                assertTrue(editor.confirmDiscard)
                action(HomeTunnelAction.KeepConditions)
                action(HomeTunnelAction.UpdateConditions { it.withoutGroup(it.groups.single().id) })
                action(HomeTunnelAction.CloseConditions)
                runCurrent()
                assertNull(state().homeEditor)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `should ask for wifi name access after conditions with a wifi name are saved`() = runTest {
        val conditions =
            HomeConditions(
                enabled = true,
                groups =
                    listOf(
                        HomeConditionGroup(
                            GroupNetwork.Wifi(checkNotNull(SsidIdentity.fromUserText("Home")))
                        )
                    ),
            )
        coEvery { repository.setLocalNetworkAccess(any(), policy) } returnsMany
            listOf(SetLocalNetworkAccessError.Conflict.left(), Unit.right())
        viewModel.uiState.test {
            awaitItem()
            viewModel.uiSideEffect.test {
                action(HomeTunnelAction.EditConditions(profile))
                action(HomeTunnelAction.UpdateConditions { HomeConditionsDraft.from(conditions) })
                action(HomeTunnelAction.SaveConditions)
                runCurrent()
                expectNoEvents()
                action(HomeTunnelAction.SaveConditions)
                runCurrent()
                assertEquals(LocalNetworkSharingSideEffect.RequestWifiNames, awaitItem())
            }
            assertNull(state().homeEditor)
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should ask for wifi name access when a tunnel that compares names is turned on`() =
        runTest {
            val conditional =
                profile.copy(
                    conditions =
                        HomeConditions(
                            enabled = true,
                            groups =
                                listOf(
                                    HomeConditionGroup(
                                        GroupNetwork.Wifi(
                                            checkNotNull(SsidIdentity.fromUserText("Home"))
                                        )
                                    )
                                ),
                        )
                )
            publish(policy.copy(homeTunnels = listOf(conditional)))
            coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
            viewModel.uiState.test {
                awaitItem()
                viewModel.uiSideEffect.test {
                    action(HomeTunnelAction.Enabled(conditional, true))
                    runCurrent()
                    assertEquals(LocalNetworkSharingSideEffect.RequestWifiNames, awaitItem())
                }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `should keep edited conditions when the installed policy changes before save`() = runTest {
        val conditions =
            HomeConditions(
                enabled = true,
                groups = listOf(HomeConditionGroup(GroupNetwork.Any, "10.4.0.0/16")),
            )
        viewModel.uiState.test {
            awaitItem()
            action(HomeTunnelAction.EditConditions(profile))
            action(HomeTunnelAction.UpdateConditions { HomeConditionsDraft.from(conditions) })
            publish(policy.copy(homeTunnels = listOf(profile.copy(enabled = true))))
            action(HomeTunnelAction.SaveConditions)
            runCurrent()

            val editor = assertIs<HomeTunnelEditor.Conditions>(state().homeEditor)
            assertEquals(conditions, editor.draft.conditions)
            assertTrue(editor.dirty)
            assertEquals(R.string.local_access_conflict, state().error)
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should share the editor guard and save the selected Home DNS identity`() = runTest {
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            val request = begin(HomeImportMode.Paste)
            viewModel.edit(null)
            viewModel.onSplitDns(SplitDnsAction.Edit)
            viewModel.setPolicyEnabled(false)
            runCurrent()
            assertNull(state().editor.draft)
            assertNull(state().splitDnsEditor.draft)
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            action(HomeTunnelAction.CancelImport(request))

            viewModel.onSplitDns(SplitDnsAction.Edit)
            assertNull(beginOrNull(HomeImportMode.Document))
            mockkObject(SplitDnsDomain)
            try {
                every { SplitDnsDomain.normalize("home") } returns "home."
                every { SplitDnsDomain.normalize("home.") } returns "home."
                viewModel.onSplitDns(
                    SplitDnsAction.Update {
                        it.copy(domains = listOf(SplitDnsDomainDraft("entry", "home")))
                    }
                )
                viewModel.onSplitDns(SplitDnsAction.Save)
                runCurrent()
            } finally {
                unmockkObject(SplitDnsDomain)
            }
            coVerify(exactly = 1) {
                repository.setLocalNetworkAccess(
                    match {
                        it.homeTunnels == policy.homeTunnels &&
                            it.splitDns.homeTunnel?.profileId == profile.id
                    },
                    policy,
                )
            }
            assertNull(state().splitDnsEditor.draft)
            cancelAndIgnoreRemainingEvents()
        }
    }
}
