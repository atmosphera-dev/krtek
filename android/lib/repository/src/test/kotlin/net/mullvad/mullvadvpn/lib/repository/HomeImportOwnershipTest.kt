package net.mullvad.mullvadvpn.lib.repository

import arrow.core.left
import arrow.core.right
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import java.io.ByteArrayInputStream
import java.util.concurrent.CountDownLatch
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.lib.grpc.ManagementService
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import org.junit.jupiter.api.Test

@OptIn(ExperimentalCoroutinesApi::class)
class HomeImportOwnershipTest {
    private val service = mockk<ManagementService> { every { settings } returns emptyFlow() }
    private val preview =
        HomeImportPreview(
            HomeImportDraft("owned"),
            listOf("10.0.0.0/24"),
            HomeImportPreview.Peer(listOf("10.0.0.0/24"), "home.example", 51820, null),
            HomeImportPreview.Network(listOf("10.0.0.2/24"), null, emptyList(), emptyList()),
            amneziaWg = false,
            ignored = emptyList(),
        )
    private val manual =
        HomeImportSource.Manual(
            HomeImportSource.Manual.Local("key", "10.0.0.2/24"),
            HomeImportSource.Manual.Peer("peer", "10.0.0.0/24", "home.example:51820"),
        )

    @Test
    fun `ensure all entry paths transfer active previews without releasing them`() = runTest {
        val repository = SettingsRepository(service, StandardTestDispatcher(testScheduler))
        coEvery { service.previewHomeImport(any(), any()) } coAnswers
            {
                secondArg<(HomeImportDraft) -> Unit>()(preview.draft)
                preview.right()
            }
        assertEquals(preview.right(), repository.previewHomeImport("paste"))
        assertEquals(
            preview.right(),
            repository.previewHomeImport { ByteArrayInputStream(byteArrayOf(1)) },
        )
        assertEquals(preview.right(), repository.previewHomeImport(manual))
        coVerify(exactly = 3) { service.previewHomeImport(any(), any()) }
        coVerify(exactly = 0) { service.cancelHomeImport(any()) }
    }

    @Test
    fun `ensure cancelled RPC releases its late draft before next preview and skips cancelled waiter`() =
        runTest {
            val repository = SettingsRepository(service, StandardTestDispatcher(testScheduler))
            val reply = CompletableDeferred<Unit>()
            val cleanup = CompletableDeferred<Unit>()
            val events = mutableListOf<String>()
            coEvery { service.previewHomeImport(any(), any()) } coAnswers
                {
                    withContext(NonCancellable) {
                        events += "preview"
                        reply.await()
                        secondArg<(HomeImportDraft) -> Unit>()(preview.draft)
                        preview.right()
                    }
                }
            coEvery { service.cancelHomeImport(preview.draft) } coAnswers
                {
                    events += "release"
                    cleanup.await()
                    events += "released"
                    Unit.right()
                }
            var delivered = false
            val first = launch {
                repository.previewHomeImport("first")
                delivered = true
            }
            runCurrent()
            first.cancel()
            val abandoned = launch { repository.previewHomeImport(manual) }
            val next = launch { repository.previewHomeImport("next") }
            try {
                runCurrent()
                abandoned.cancel()
                reply.complete(Unit)
                runCurrent()
                assertFalse(delivered)
                assertEquals(listOf("preview", "release"), events)
                assertFalse(next.isCompleted)
                cleanup.complete(Unit)
                runCurrent()
                assertEquals(listOf("preview", "release", "released", "preview"), events)
                assertTrue(first.isCancelled)
                assertTrue(next.isCompleted)
                coVerify(exactly = 1) { service.cancelHomeImport(preview.draft) }
            } finally {
                reply.complete(Unit)
                cleanup.complete(Unit)
                first.join()
                abandoned.join()
                next.join()
            }
        }

    @Test
    fun `ensure cancellation at RPC return cannot transfer a draft and clears paste bytes`() =
        runTest {
            val repository = SettingsRepository(service, StandardTestDispatcher(testScheduler))
            lateinit var caller: Job
            var bytes = byteArrayOf()
            coEvery { service.previewHomeImport(any(), any()) } coAnswers
                {
                    bytes = firstArg<HomeImportSource.Configuration>().bytes
                    caller.cancel()
                    secondArg<(HomeImportDraft) -> Unit>()(preview.draft)
                    preview.right()
                }
            coEvery { service.cancelHomeImport(preview.draft) } returns Unit.right()
            var delivered = false
            launch {
                caller = currentCoroutineContext()[Job]!!
                repository.previewHomeImport("secret")
                delivered = true
            }
                .join()
            assertFalse(delivered)
            assertTrue(bytes.isNotEmpty() && bytes.all { it == 0.toByte() })
            coVerify(exactly = 1) { service.cancelHomeImport(preview.draft) }
        }

    @Test
    fun `ensure errors and cancellation propagate without inventing a draft or locking later requests`() =
        runTest {
            val repository = SettingsRepository(service, StandardTestDispatcher(testScheduler))
            coEvery { service.previewHomeImport(any(), any()) } throws
                CancellationException("cancel")
            assertFailsWith<CancellationException> { repository.previewHomeImport(manual) }
            coEvery { service.previewHomeImport(any(), any()) } throws
                IllegalStateException("transport")
            assertFailsWith<IllegalStateException> { repository.previewHomeImport("paste") }
            coEvery { service.previewHomeImport(any(), any()) } returns
                HomeImportError.InvalidInput.left()
            assertEquals(HomeImportError.InvalidInput.left(), repository.previewHomeImport(manual))
            coVerify(exactly = 0) { service.cancelHomeImport(any()) }
        }

    @Test
    fun `ensure stalled document holds no preview mutex or policy slot and never calls daemon after cancel`() =
        runTest {
            val repository = SettingsRepository(service, Dispatchers.IO)
            val entered = CompletableDeferred<Unit>()
            val finish = CountDownLatch(1)
            val policy = LocalNetworkAccess()
            coEvery { service.previewHomeImport(manual, any()) } coAnswers
                {
                    secondArg<(HomeImportDraft) -> Unit>()(preview.draft)
                    preview.right()
                }
            coEvery { service.setLocalNetworkAccess(policy, policy) } returns Unit.right()
            val document = launch {
                repository.previewHomeImport {
                    entered.complete(Unit)
                    while (true) {
                        try {
                            finish.await()
                            break
                        } catch (_: InterruptedException) {
                            // Provider ignores interruption during open.
                        }
                    }
                    ByteArrayInputStream(byteArrayOf(1))
                }
                error("Cancelled acquisition must not return")
            }
            try {
                entered.await()
                document.cancel()
                assertEquals(Unit.right(), repository.setLocalNetworkAccess(policy, policy))
                assertEquals(preview.right(), repository.previewHomeImport(manual))
            } finally {
                finish.countDown()
                document.join()
            }
            assertTrue(document.isCancelled)
            coVerify(exactly = 1) { service.previewHomeImport(any(), any()) }
            coVerify(exactly = 1) { service.setLocalNetworkAccess(policy, policy) }
            coVerify(exactly = 0) { service.cancelHomeImport(any()) }
        }
}
