package net.mullvad.mullvadvpn.feature.home.impl.connect

import kotlin.math.PI
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import org.junit.jupiter.api.Test

class PlaceholderOrbitTest {
    @Test
    fun `should place opposite stars around the hat centre in the artwork`() {
        val halfTurn = PI.toFloat()
        for (angle in listOf(0f, halfTurn / 4, halfTurn / 2)) {
            val centre =
                (placeholderOrbitPoint(angle) + placeholderOrbitPoint(angle + halfTurn)) / 2f
            assertEquals(0.5f, centre.x, 0.0001f)
            assertEquals(0.24f, centre.y, 0.0001f)
        }
        assertTrue(placeholderOrbitPoint(0f).x > 0.5f)
        assertTrue(placeholderOrbitPoint(halfTurn / 2).y > 0.24f)
    }
}
