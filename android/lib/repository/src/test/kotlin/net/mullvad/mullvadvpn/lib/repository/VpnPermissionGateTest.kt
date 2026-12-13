package net.mullvad.mullvadvpn.lib.repository

import arrow.core.Either
import arrow.core.left
import arrow.core.right
import io.mockk.mockk
import kotlin.test.assertEquals
import kotlin.test.assertFalse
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

    @Test
    fun `ensure prepared request runs only its action`() = runTest {
        gate.request { actions++ }
        assertEquals(1, actions)
        assertFalse(gate.pending.value)
    }

    @Test
    fun `ensure consent retains first action and consumes grant once`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        gate.request { actions += 100 }
        assertEquals(listOf<PrepareError>(consent), errors)
        assertTrue(gate.pending.value)
        assertEquals(0, actions)
        preparation = Prepared.right()
        gate.complete(true)
        gate.complete(true)
        assertEquals(1, actions)
        assertFalse(gate.pending.value)
    }

    @Test
    fun `ensure denial consumes request without action`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        gate.complete(false)
        gate.complete(false)
        assertEquals(1, denied)
        assertEquals(0, actions)
        assertFalse(gate.pending.value)
    }

    @Test
    fun `ensure always on errors do not retain requests`() = runTest {
        val alwaysOnErrors =
            listOf(PrepareError.OtherLegacyAlwaysOnVpn, PrepareError.OtherAlwaysOnApp("VPN"))
        for (error in alwaysOnErrors) {
            preparation = error.left()
            gate.request { actions++ }
            assertFalse(gate.pending.value)
            assertEquals(error, errors.last())
        }
        gate.complete(true)
        assertEquals(0, actions)
    }

    @Test
    fun `ensure grant rechecks preparation and never launches an orphan consent`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        gate.complete(true)
        assertEquals(1, denied)
        assertEquals(listOf<PrepareError>(consent), errors)
        gate.request { actions++ }
        preparation = PrepareError.OtherLegacyAlwaysOnVpn.left()
        gate.complete(true)
        assertEquals(PrepareError.OtherLegacyAlwaysOnVpn, errors.last())
        assertEquals(0, actions)
    }

    @Test
    fun `ensure cancel retains retired result slot until old grant drains`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        gate.cancel()
        assertTrue(gate.pending.value)
        gate.request { actions += 100 }
        preparation = Prepared.right()
        gate.complete(true)
        assertEquals(0, actions)
        assertFalse(gate.pending.value)
        gate.request { actions++ }
        assertEquals(1, actions)
    }

    @Test
    fun `ensure launch failure releases slot and close permanently rejects work`() = runTest {
        preparation = consent.left()
        gate.request { actions++ }
        gate.launchFailed()
        assertFalse(gate.pending.value)
        gate.request { actions++ }
        gate.close()
        preparation = Prepared.right()
        gate.complete(true)
        gate.request { actions++ }
        assertEquals(0, actions)
    }
}
