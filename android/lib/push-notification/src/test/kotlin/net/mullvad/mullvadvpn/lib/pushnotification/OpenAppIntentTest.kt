package net.mullvad.mullvadvpn.lib.pushnotification

import android.content.Intent
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkConstructor
import io.mockk.unmockkAll
import io.mockk.verify
import net.mullvad.mullvadvpn.lib.common.util.openAppIntent
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Test

class OpenAppIntentTest {
    @AfterEach
    fun tearDown() {
        unmockkAll()
    }

    @Test
    fun `should leave the choice of launcher alias to the system`() {
        mockkConstructor(Intent::class)
        every { anyConstructed<Intent>().addCategory(any()) } returns mockk()
        every { anyConstructed<Intent>().setPackage(any()) } returns mockk()
        every { anyConstructed<Intent>().selector = any() } returns Unit

        openAppIntent("example.client")

        verify(exactly = 1) { anyConstructed<Intent>().addCategory(Intent.CATEGORY_LAUNCHER) }
        verify(exactly = 1) { anyConstructed<Intent>().setPackage("example.client") }
        verify(exactly = 1) { anyConstructed<Intent>().selector = any() }
        // A fixed component would start the same identity whichever one is active
        verify(exactly = 0) { anyConstructed<Intent>().setClassName(any<String>(), any()) }
        verify(exactly = 0) { anyConstructed<Intent>().component = any() }
    }
}
