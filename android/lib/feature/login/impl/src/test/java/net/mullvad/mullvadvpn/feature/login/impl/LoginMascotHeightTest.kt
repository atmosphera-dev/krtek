package net.mullvad.mullvadvpn.feature.login.impl

import androidx.compose.ui.unit.dp
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class LoginMascotHeightTest {
    @Test
    fun `should leave more viewport space for the form on compact screens`() {
        assertEquals(140.dp, loginMascotHeight(500.dp))
    }

    @Test
    fun `should use the full hero height on tall screens`() {
        assertEquals(200.dp, loginMascotHeight(800.dp))
    }
}
