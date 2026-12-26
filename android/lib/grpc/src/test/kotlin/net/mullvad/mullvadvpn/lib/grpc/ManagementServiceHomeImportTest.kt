package net.mullvad.mullvadvpn.lib.grpc

import arrow.core.Either
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import io.mockk.spyk
import java.io.File
import java.io.IOException
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import mullvad_daemon.management_interface.DaemonEvent
import mullvad_daemon.management_interface.HomeImportPreview as WireHomeImportPreview
import mullvad_daemon.management_interface.HomeImportRefusal
import mullvad_daemon.management_interface.HomeImportResult
import mullvad_daemon.management_interface.ManagementServiceClient
import net.mullvad.mullvadvpn.lib.model.ApiAccessMethodSetting
import net.mullvad.mullvadvpn.lib.model.AppVersionInfo
import net.mullvad.mullvadvpn.lib.model.DeviceState
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.RelayList
import net.mullvad.mullvadvpn.lib.model.Settings
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.model.TunnelState
import org.junit.jupiter.api.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ManagementServiceHomeImportTest {
    @Test
    fun `should preview only after the rebound daemon answers`() = runTest {
        val fixture = Fixture(this)
        fixture.service.start()
        runCurrent()
        fixture.service.stop()
        runCurrent()
        fixture.reply = CompletableDeferred()

        val preview = async { fixture.service.previewHomeImport(SOURCE) {} }
        fixture.service.start()
        runCurrent()

        assertFalse(preview.isCompleted, "Preview completed before the new daemon answered")
        coVerify(exactly = 0) { fixture.rpc.PreviewHomeImport().execute(any()) }

        fixture.reply.complete(Unit)
        assertEquals(Either.Right(fixture.wirePreview.toHomeImportPreview()), preview.await())
        coVerify(exactly = 1) { fixture.rpc.PreviewHomeImport().execute(any()) }
    }

    @Test
    fun `should return unavailable without previewing if the daemon never answers`() = runTest {
        val fixture = Fixture(this)
        fixture.reply = CompletableDeferred()
        fixture.service.start()

        assertEquals(
            Either.Left(HomeImportError.Unavailable),
            fixture.service.previewHomeImport(SOURCE) { error("Unexpected draft") },
        )
        coVerify(exactly = 0) { fixture.rpc.PreviewHomeImport().execute(any()) }
    }

    @Test
    fun `should not send a cancelled preview after the daemon answers`() = runTest {
        val fixture = Fixture(this)
        fixture.reply = CompletableDeferred()
        fixture.service.start()
        val preview = async {
            fixture.service.previewHomeImport(SOURCE) { error("Unexpected draft") }
        }
        runCurrent()

        preview.cancelAndJoin()
        fixture.reply.complete(Unit)
        runCurrent()

        assertTrue(preview.isCancelled)
        coVerify(exactly = 0) { fixture.rpc.PreviewHomeImport().execute(any()) }
    }

    @Test
    fun `should record an in-flight draft when its caller is cancelled`() = runTest {
        val fixture = Fixture(this)
        val response = CompletableDeferred<HomeImportResult>()
        coEvery { fixture.rpc.PreviewHomeImport().execute(any()) } coAnswers { response.await() }
        fixture.service.start()
        var draft: HomeImportDraft? = null
        val preview = async { fixture.service.previewHomeImport(SOURCE) { draft = it } }
        runCurrent()
        coVerify(exactly = 1) { fixture.rpc.PreviewHomeImport().execute(any()) }

        preview.cancel()
        response.complete(fixture.wireResult)
        preview.join()

        assertTrue(preview.isCancelled)
        assertEquals(DRAFT, draft)
    }

    @Test
    fun `should return a refusal without recording a draft`() = runTest {
        val fixture = Fixture(this)
        coEvery { fixture.rpc.PreviewHomeImport().execute(any()) } returns
            HomeImportResult(
                HomeImportResult.Result.Refusal(
                    HomeImportRefusal(reason = HomeImportRefusal.Reason.ADMIN_LINK)
                )
            )
        fixture.service.start()

        assertEquals(
            Either.Left(HomeImportError.AdminLink),
            fixture.service.previewHomeImport(SOURCE) { error("Unexpected draft") },
        )
    }

    @Test
    fun `should never send opted-in DNS to a daemon that would ignore it`() = runTest {
        for (supported in listOf(false, true)) {
            val fixture = Fixture(this)
            coEvery { fixture.service["getSettings"]() } returns
                mockk<Settings> {
                    every { localNetworkAccess } returns
                        LocalNetworkAccess(supportsSplitDnsPathModes = supported)
                }
            fixture.service.start()
            runCurrent()
            val confirmation =
                HomeImportConfirmation(
                    DRAFT,
                    splitDns = SplitDnsPolicy(pathMode = SplitDnsPathMode.Tunnel),
                )
            val expected =
                if (supported) Either.Right(Unit) else Either.Left(HomeImportError.Unexpected)
            assertEquals(expected, fixture.service.confirmHomeImport(confirmation))
            coVerify(exactly = if (supported) 1 else 0) {
                fixture.rpc.ConfirmHomeImport().execute(confirmation.toHomeImportConfirm())
            }
            fixture.service.stop()
            runCurrent()
        }
    }

    @Test
    fun `should wait for confirm and cancel without retrying a sent request`() = runTest {
        val fixture = Fixture(this)
        fixture.reply = CompletableDeferred()
        coEvery { fixture.rpc.ConfirmHomeImport().execute(any()) } throws
            IOException("lost response")
        fixture.service.start()
        val saved = async { fixture.service.confirmHomeImport(HomeImportConfirmation(DRAFT)) }
        val cancelled = async { fixture.service.cancelHomeImport(DRAFT) }
        runCurrent()

        assertFalse(saved.isCompleted)
        assertFalse(cancelled.isCompleted)
        coVerify(exactly = 0) { fixture.rpc.ConfirmHomeImport().execute(any()) }
        coVerify(exactly = 0) { fixture.rpc.CancelHomeImport().execute(any()) }

        fixture.reply.complete(Unit)
        assertEquals(Either.Left(HomeImportError.Unexpected), saved.await())
        assertEquals(Either.Right(Unit), cancelled.await())
        coVerify(exactly = 1) { fixture.rpc.ConfirmHomeImport().execute(any()) }
        coVerify(exactly = 1) { fixture.rpc.CancelHomeImport().execute(any()) }
    }

    private class Fixture(scope: TestScope) {
        var reply = CompletableDeferred(Unit)
        val rpc = mockk<ManagementServiceClient>(relaxed = true)
        val wirePreview = WireHomeImportPreview(draft = DRAFT.toWireDraft())
        val wireResult = HomeImportResult(HomeImportResult.Result.Draft(wirePreview))
        val service =
            spyk(
                ManagementService(
                    File("unused-home-import.sock"),
                    false,
                    scope.backgroundScope,
                    StandardTestDispatcher(scope.testScheduler),
                ),
                recordPrivateCalls = true,
            )

        init {
            every { service getProperty "grpc" } returns rpc
            coEvery { rpc.EventsListen().executeIn(any(), Unit) } returns Channel<DaemonEvent>()
            coEvery { service["getTunnelState"]() } coAnswers
                {
                    reply.await()
                    TunnelState.Disconnected(null)
                }
            coEvery { service["getDeviceState"]() } returns mockk<DeviceState>()
            coEvery { service["getSettings"]() } returns mockk<Settings>()
            coEvery { service["getVersionInfo"]() } returns Either.Right(mockk<AppVersionInfo>())
            coEvery { service["getRelayList"]() } returns mockk<RelayList>()
            coEvery { service["getCurrentApiAccessMethod"]() } returns
                mockk<ApiAccessMethodSetting>()
            coEvery { rpc.PreviewHomeImport().execute(any()) } coAnswers
                {
                    if (!reply.isCompleted) throw IOException("daemon is rebinding")
                    wireResult
                }
            coEvery { rpc.ConfirmHomeImport().execute(any()) } returns Unit
            coEvery { rpc.CancelHomeImport().execute(any()) } returns Unit
        }
    }

    private companion object {
        val DRAFT = HomeImportDraft("fixture")
        val SOURCE = HomeImportSource.Configuration(byteArrayOf(1))
    }
}
