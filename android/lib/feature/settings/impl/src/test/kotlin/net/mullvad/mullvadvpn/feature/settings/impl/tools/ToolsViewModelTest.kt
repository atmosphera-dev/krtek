package net.mullvad.mullvadvpn.feature.settings.impl.tools

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer
import net.mullvad.mullvadvpn.lib.model.DnsCheckOutcome
import net.mullvad.mullvadvpn.lib.model.ToolBlockReason
import net.mullvad.mullvadvpn.lib.model.ToolRoute
import net.mullvad.mullvadvpn.lib.model.ToolRouteKind
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class ToolsViewModelTest {
    private val direct = ToolRoute(kind = ToolRouteKind.DIRECT)
    private val reply = PingProbe(PingOutcome.REPLY, true, 1.0)

    @Test
    fun `literal IP should skip DNS and complete four probes before editing clears the route`() =
        runTest {
            val model = PingViewModel({ direct }, { error("no DNS for literal") }, { reply })
            model.edit("192.0.2.10")
            model.start()
            runCurrent()
            assertEquals(List(4) { reply }, model.uiState.value.probes)
            assertEquals(direct, model.uiState.value.route)
            model.edit("192.0.2.20")
            assertNull(model.uiState.value.route)
            assertEquals(emptyList<PingProbe>(), model.uiState.value.probes)
        }

    @Test
    fun `private DNS should block hostname probes before route inspection`() = runTest {
        val route = ToolRoute(ToolRouteKind.BLOCKED, ToolBlockReason.PRIVATE_DNS)
        val model =
            PingViewModel(
                { error("no route inspection for failed hostname") },
                {
                    listOf(
                        DnsCheckAnswer(
                            false,
                            DnsCheckOutcome.BLOCKED,
                            null,
                            emptyList(),
                            0L,
                            null,
                            route,
                        )
                    )
                },
                { error("no send") },
            )
        model.edit("nas.home")
        model.start()
        runCurrent()
        assertEquals(PingMessage.PRIVATE_DNS, model.uiState.value.message)
        assertNull(model.uiState.value.route)
    }

    @Test
    fun `route change should retain only probes completed under the initial route`() = runTest {
        var calls = 0
        val model =
            PingViewModel(
                { if (++calls < 5) direct else direct.copy(networkHandle = 7L) },
                { error("no DNS for literal") },
                { reply },
            )
        model.edit("192.0.2.10")
        model.start()
        runCurrent()
        assertEquals(listOf(reply), model.uiState.value.probes)
        assertEquals(direct, model.uiState.value.route)
        assertEquals(PingMessage.NETWORK_CHANGED, model.uiState.value.message)
    }

    @Test
    fun `stop should cancel a pending probe and retain completed replies`() = runTest {
        var calls = 0
        val model =
            PingViewModel(
                { direct },
                { error("no DNS") },
                {
                    if (++calls == 1) reply else awaitCancellation()
                },
            )
        model.edit("192.0.2.10")
        model.start()
        runCurrent()
        model.stop()
        runCurrent()
        assertEquals(listOf(reply), model.uiState.value.probes)
        assertFalse(model.uiState.value.running)
    }

    @Test
    fun `editing DNS should clear the answer and the next check should invoke the daemon`() =
        runTest {
            val names = mutableListOf<String>()
            val model = DnsCheckViewModel {
                names += it
                emptyList()
            }
            model.edit("nas.home")
            model.start()
            runCurrent()
            assertEquals(emptyList<DnsCheckAnswer>(), model.uiState.value.answers)
            model.edit("new.home")
            assertNull(model.uiState.value.answers)
            model.start()
            runCurrent()
            assertEquals(listOf("nas.home", "new.home"), names)
        }
}
