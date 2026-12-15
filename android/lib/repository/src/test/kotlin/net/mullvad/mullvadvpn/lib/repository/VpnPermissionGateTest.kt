package net.mullvad.mullvadvpn.lib.repository

import arrow.core.Either
import arrow.core.left
import arrow.core.right
import io.mockk.mockk
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertTrue
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.model.PrepareError
import net.mullvad.mullvadvpn.lib.model.Prepared
import org.junit.jupiter.api.Test

class VpnPermissionGateTest {
    private val consent = PrepareError.NotPrepared(mockk())
    private var preparation: Either<PrepareError, Prepared> = Prepared.right()
    private val errors = mutableListOf<PrepareError>()
    private var denied = 0
    private var actions = 0
    private val gate = VpnPermissionGate({ preparation }, { errors.add(it) }, { denied++ })

    private fun launchLatest() {
        assertTrue(gate.markLaunched(assertIs<PrepareError.NotPrepared>(errors.last())))
    }

    @Test
    fun `ensure prepared request runs only its action`() = runTest {
        gate.request { actions++ }
        assertEquals(1, actions)
        assertFalse(gate.isLaunched)
    }

    @Test
    fun `ensure a second request replaces undelivered consent`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        val stale = assertIs<PrepareError.NotPrepared>(errors.single())
        gate.request { actions += 100 }
        assertEquals(listOf<PrepareError>(consent, consent), errors)
        assertFalse(gate.markLaunched(stale))
        gate.complete(true)
        assertEquals(0, actions)
        launchLatest()
        preparation = Prepared.right()
        gate.complete(true)
        assertEquals(100, actions)
    }

    @Test
    fun `ensure consent retains first action and consumes grant once`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        launchLatest()
        gate.request { actions += 100 }
        assertEquals(listOf<PrepareError>(consent), errors)
        assertTrue(gate.isLaunched)
        assertEquals(0, actions)
        preparation = Prepared.right()
        gate.complete(true)
        gate.complete(true)
        assertEquals(1, actions)
        assertFalse(gate.isLaunched)
    }

    @Test
    fun `ensure denial consumes request without action`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        launchLatest()
        gate.complete(false)
        gate.complete(false)
        assertEquals(1, denied)
        assertEquals(0, actions)
        assertFalse(gate.isLaunched)
    }

    @Test
    fun `ensure always on errors do not retain requests`() = runTest {
        val alwaysOnErrors =
            listOf(PrepareError.OtherLegacyAlwaysOnVpn, PrepareError.OtherAlwaysOnApp("VPN"))
        for (error in alwaysOnErrors) {
            preparation = error.left()
            gate.request { actions++ }
            assertFalse(gate.isLaunched)
            assertEquals(error, errors.last())
        }
        gate.complete(true)
        assertEquals(0, actions)
    }

    @Test
    fun `ensure grant rechecks preparation and never launches an orphan consent`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        launchLatest()
        gate.complete(true)
        assertEquals(1, denied)
        assertEquals(listOf<PrepareError>(consent), errors)
        gate.request { actions++ }
        launchLatest()
        preparation = PrepareError.OtherLegacyAlwaysOnVpn.left()
        gate.complete(true)
        assertEquals(PrepareError.OtherLegacyAlwaysOnVpn, errors.last())
        assertEquals(0, actions)
    }

    @Test
    fun `ensure cancel retains retired result slot until old grant drains`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        launchLatest()
        gate.cancel()
        assertTrue(gate.isLaunched)
        gate.request { actions += 100 }
        preparation = Prepared.right()
        gate.complete(true)
        assertEquals(0, actions)
        assertFalse(gate.isLaunched)
        gate.request { actions++ }
        assertEquals(1, actions)
    }

    @Test
    fun `ensure cancelling queued consent invalidates its effect without reserving the launcher`() =
        runTest {
            preparation = consent.left()
            gate.request { actions++ }
            val cancelled = assertIs<PrepareError.NotPrepared>(errors.single())
            gate.cancel()
            assertFalse(gate.markLaunched(cancelled))
            assertFalse(gate.isLaunched)
            gate.complete(true)
            assertEquals(0, actions)
            preparation = Prepared.right()
            gate.request { actions += 100 }
            assertEquals(100, actions)
        }

    @Test
    fun `ensure launch failure releases slot and close permanently rejects work`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        launchLatest()
        gate.launchFailed()
        assertFalse(gate.isLaunched)
        gate.request { actions++ }
        launchLatest()
        gate.close()
        preparation = Prepared.right()
        gate.complete(true)
        gate.request { actions++ }
        assertEquals(0, actions)
    }
}
