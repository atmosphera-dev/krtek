package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelStore
import app.cash.turbine.test
import arrow.core.left
import arrow.core.right
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import java.io.InputStream
import java.util.UUID
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.model.DeleteHomeTunnelError
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalNetworkStatus
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import net.mullvad.mullvadvpn.lib.model.Settings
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
            ignored = emptyList(),
        )
    private val settings = MutableStateFlow<Settings?>(null)
    private val status = MutableStateFlow<LocalNetworkStatus?>(null)
    private val repository =
        mockk<SettingsRepository> {
            every { settingsUpdates } returns settings
            every { localNetworkStatus } returns status
            every { homeTunnelStatus } returns MutableStateFlow(null)
        }
    private val saved = SavedStateHandle()
    private val store = ViewModelStore()
    private lateinit var viewModel: LocalNetworkSharingViewModel

    @BeforeEach
    fun setup() {
        publish(policy)
        coEvery { repository.cancelHomeImport(preview.draft) } returns Unit.right()
        viewModel = LocalNetworkSharingViewModel(false, repository, saved)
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

    private fun TestScope.beginOrNull(mode: HomeImportMode): UUID? {
        action(HomeTunnelAction.BeginImport(mode))
        runCurrent()
        return (state().homeEditor as? HomeTunnelEditor.Import)?.requestId
    }

    private fun TestScope.begin(mode: HomeImportMode) = assertNotNull(beginOrNull(mode))

    private fun importEditor() = assertIs<HomeTunnelEditor.Import>(state().homeEditor)

    private fun routesEditor() = assertIs<HomeTunnelEditor.Routes>(state().homeEditor)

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
            action(HomeTunnelAction.PreviewText(cancelled, checkNotNull(decoded)))
            assertNull(importEditor().preview)
            action(HomeTunnelAction.PreviewText(active, checkNotNull(decoded)))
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
    fun `should release a dismissed late preview before accepting another writer`() = runTest {
        val pending = CompletableDeferred<HomeImportPreview>()
        coEvery { repository.previewHomeImport("fixture") } coAnswers { pending.await().right() }
        viewModel.uiState.test {
            awaitItem()
            val request = begin(HomeImportMode.Paste)
            action(HomeTunnelAction.PreviewText(request, "fixture"))
            runCurrent()
            assertTrue(importEditor().previewLoading)
            action(HomeTunnelAction.CancelImport(request))
            assertNull(beginOrNull(HomeImportMode.Manual))
            action(HomeTunnelAction.Enabled(profile, true))
            pending.complete(preview)
            runCurrent()
            assertNull(state().homeEditor)
            assertFalse(state().saving)
            coVerify(exactly = 1) { repository.cancelHomeImport(preview.draft) }
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            begin(HomeImportMode.Manual)
            cancelAndIgnoreRemainingEvents()
        }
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

        val pending = CompletableDeferred<HomeImportPreview>()
        coEvery { repository.previewHomeImport("pending") } coAnswers { pending.await().right() }
        viewModel = LocalNetworkSharingViewModel(false, repository, SavedStateHandle())
        store.put("home-settings", viewModel)
        viewModel.uiState.test {
            awaitItem()
            val late = begin(HomeImportMode.Paste)
            action(HomeTunnelAction.PreviewText(late, "pending"))
            runCurrent()
            store.clear()
            pending.complete(preview)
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
        action(HomeTunnelAction.Enabled(profile, true))
        runCurrent()
        coVerify(exactly = 1) { repository.setLocalNetworkAccess(switched, policy) }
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
            viewModel.onSplitDns(SplitDnsAction.SelectHome(null))
            viewModel.onSplitDns(SplitDnsAction.Save)
            runCurrent()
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
