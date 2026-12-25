package net.mullvad.talpid

import android.net.ConnectivityManager
import io.mockk.every
import io.mockk.mockk
import io.mockk.slot
import io.mockk.verify
import kotlin.test.assertEquals
import org.junit.jupiter.api.Test

class CaptureSetUpObserverTest {
    private val connectivity = mockk<ConnectivityManager>(relaxed = true)
    private var changes = 0
    private val observer = CaptureSetUpObserver(connectivity) { changes++ }

    @Test
    fun `should report a new default network and an opened app`() {
        val callback = slot<ConnectivityManager.NetworkCallback>()
        every { connectivity.registerDefaultNetworkCallback(capture(callback)) } returns Unit
        observer.start()
        assertEquals(0, changes)
        callback.captured.onAvailable(mockk())
        assertEquals(1, changes)
        observer.appOpened()
        assertEquals(2, changes)
        observer.close()
        observer.close()
        verify(exactly = 1) { connectivity.unregisterNetworkCallback(callback.captured) }
    }

    @Test
    fun `should still report an opened app when Android refuses the callback`() {
        every {
            connectivity.registerDefaultNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        } throws SecurityException("denied")
        observer.start()
        observer.appOpened()
        assertEquals(1, changes)
        observer.close()
        verify(exactly = 0) {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        }
    }
}
