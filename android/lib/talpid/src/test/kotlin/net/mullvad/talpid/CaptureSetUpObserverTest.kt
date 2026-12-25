package net.mullvad.talpid

import android.app.AppOpsManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.Process
import android.os.UserManager
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkConstructor
import io.mockk.mockkStatic
import io.mockk.slot
import io.mockk.unmockkAll
import io.mockk.verify
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.common.util.OP_ACTIVATE_VPN
import net.mullvad.mullvadvpn.lib.common.util.hasVpnPermission
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test

class CaptureSetUpObserverTest {
    private val connectivity = mockk<ConnectivityManager>(relaxed = true)
    private val appOps = mockk<AppOpsManager>(relaxed = true)
    private val context = mockk<Context>()
    private val changes = mutableListOf<Boolean>()
    private val default = slot<ConnectivityManager.NetworkCallback>()
    private val vpns = mutableListOf<ConnectivityManager.NetworkCallback>()
    private val permission = slot<AppOpsManager.OnOpChangedListener>()
    private var allowed = AppOpsManager.MODE_ALLOWED
    private var oldSdk = 0

    @BeforeEach
    fun setup() {
        oldSdk = Build.VERSION.SDK_INT
        LocalCaptureTestPlatform.setSdk(33)
        mockkStatic(Process::class)
        every { Process.myUid() } returns UID
        every { context.packageName } returns PACKAGE
        every { context.getSystemService(ConnectivityManager::class.java) } returns connectivity
        every { context.getSystemService(AppOpsManager::class.java) } returns appOps
        every { context.getSystemService(UserManager::class.java) } returns
            mockk { every { userProfiles } returns listOf(mockk()) }
        every { appOps.unsafeCheckOpNoThrow(OP_ACTIVATE_VPN, UID, PACKAGE) } answers { allowed }
        @Suppress("DEPRECATION")
        every { appOps.checkOpNoThrow(OP_ACTIVATE_VPN, UID, PACKAGE) } answers { allowed }
        every { appOps.startWatchingMode(OP_ACTIVATE_VPN, PACKAGE, capture(permission)) } returns
            Unit
        mockkConstructor(NetworkRequest.Builder::class)
        val builder = mockk<NetworkRequest.Builder>()
        every { anyConstructed<NetworkRequest.Builder>().removeCapability(any()) } returns builder
        every { builder.addTransportType(any()) } returns builder
        every { builder.setIncludeOtherUidNetworks(true) } returns builder
        every { builder.build() } returns mockk()
        every { connectivity.registerDefaultNetworkCallback(capture(default)) } returns Unit
        every { connectivity.registerNetworkCallback(any<NetworkRequest>(), capture(vpns)) } returns
            Unit
        present()
    }

    @AfterEach
    fun cleanup() {
        unmockkAll()
        LocalCaptureTestPlatform.setSdk(oldSdk)
    }

    private fun observer(ownInterfaces: Set<String> = emptySet()) =
        CaptureSetUpObserver(context, { ownInterfaces }) { changes += it }

    private fun vpn(handle: Long, owner: Int = -1, name: String = "tun9"): Network {
        val network = mockk<Network> { every { networkHandle } returns handle }
        every { connectivity.getNetworkCapabilities(network) } returns
            mockk {
                every { hasTransport(NetworkCapabilities.TRANSPORT_VPN) } returns true
                every { ownerUid } returns owner
            }
        every { connectivity.getLinkProperties(network) } returns
            mockk<LinkProperties> { every { interfaceName } returns name }
        return network
    }

    @Suppress("DEPRECATION")
    private fun present(vararg networks: Network) {
        every { connectivity.allNetworks } returns arrayOf(*networks)
    }

    @Test
    fun `should report changes and say which ones the user explained`() {
        val observer = observer()
        observer.start()
        assertTrue(changes.isEmpty())
        default.captured.onAvailable(mockk())
        observer.appOpened()
        vpns.forEach { it.onAvailable(vpn(2)) }
        vpns.forEach { it.onLost(vpn(2)) }
        permission.captured.onOpChanged(OP_ACTIVATE_VPN, "another.app")
        assertEquals(List(6) { false }, changes)
        permission.captured.onOpChanged(OP_ACTIVATE_VPN, PACKAGE)
        assertTrue(changes.last())
        allowed = AppOpsManager.MODE_IGNORED
        permission.captured.onOpChanged(OP_ACTIVATE_VPN, PACKAGE)
        assertFalse(changes.last())
        observer.close()
        verify(exactly = 1) { appOps.stopWatchingMode(permission.captured) }
        verify(exactly = 1) { connectivity.unregisterNetworkCallback(default.captured) }
        vpns.forEach { verify(exactly = 1) { connectivity.unregisterNetworkCallback(it) } }
    }

    @Test
    fun `should name the missing permission before another VPN`() {
        val observer = observer()
        observer.start()
        assertEquals(CaptureSetUpBlock.NONE, observer.block())
        present(vpn(2))
        assertEquals(CaptureSetUpBlock.OTHER_VPN, observer.block())
        allowed = AppOpsManager.MODE_IGNORED
        assertEquals(CaptureSetUpBlock.NO_PERMISSION, observer.block())
    }

    @Test
    fun `should not take its own VPN for another one on any supported API`() {
        for (api in listOf(28, 29, 30, 33)) {
            LocalCaptureTestPlatform.setSdk(api)
            val observer = observer(setOf("tun7"))
            observer.start()
            present(vpn(1, owner = UID, name = "tun7"))
            assertEquals(CaptureSetUpBlock.NONE, observer.block(), "API $api")
            present(vpn(2))
            assertEquals(CaptureSetUpBlock.OTHER_VPN, observer.block(), "API $api")
            present()
            assertEquals(CaptureSetUpBlock.NONE, observer.block(), "API $api")
        }
    }

    @Test
    fun `should not blame another user's VPN that came while its own was up`() {
        val observer = observer()
        observer.start()
        val foreign = vpn(3)
        present(vpn(1, owner = UID), foreign)
        // Only the callback for all users' networks reports it.
        vpns.last().onAvailable(foreign)
        present(foreign)
        assertEquals(CaptureSetUpBlock.NONE, observer.block())
        // This one applies to the app, so it is of the same user.
        vpns.first().onAvailable(foreign)
        assertEquals(CaptureSetUpBlock.OTHER_VPN, observer.block())
    }

    @Test
    fun `should keep working when Android refuses to report changes`() {
        every {
            connectivity.registerDefaultNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        } throws SecurityException("denied")
        every {
            connectivity.registerNetworkCallback(
                any<NetworkRequest>(),
                any<ConnectivityManager.NetworkCallback>(),
            )
        } throws SecurityException("denied")
        every { appOps.startWatchingMode(any<String>(), any(), any()) } throws
            SecurityException("denied")
        val observer = observer()
        observer.start()
        present(vpn(2))
        assertEquals(CaptureSetUpBlock.OTHER_VPN, observer.block())
        observer.close()
        verify(exactly = 0) {
            connectivity.unregisterNetworkCallback(any<ConnectivityManager.NetworkCallback>())
        }
    }

    @Test
    fun `should only read the VPN permission`() {
        assertTrue(context.hasVpnPermission())
        allowed = AppOpsManager.MODE_IGNORED
        assertFalse(context.hasVpnPermission())
        LocalCaptureTestPlatform.setSdk(28)
        assertFalse(context.hasVpnPermission())
        every { appOps.checkOpNoThrow(any<String>(), any(), any()) } throws
            IllegalArgumentException("unknown operation")
        assertTrue(context.hasVpnPermission(), "Android still decides when it is set up")
    }

    companion object {
        private const val UID = 10181
        private const val PACKAGE = "test.app"
    }
}
