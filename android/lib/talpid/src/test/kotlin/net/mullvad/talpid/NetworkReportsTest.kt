package net.mullvad.talpid

import java.net.InetAddress
import net.mullvad.talpid.model.NetworkState
import net.mullvad.talpid.model.RouteInfo
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertSame
import org.junit.jupiter.api.Test

class NetworkReportsTest {
    private val reports = NetworkReports()
    private val old = network(1)
    private val new = network(2)

    private fun network(handle: Long) =
        NetworkState(handle, arrayListOf<RouteInfo>(), arrayListOf<InetAddress>())

    /** Android refuses an interface; [during] is what it reports meanwhile. */
    private fun refused(during: () -> Unit = {}) {
        val before = reports.snapshot()
        reports.invalidate()
        assertNull(reports.current)
        during()
        // The end of the refused interface forgets the network once more.
        reports.invalidate()
        reports.restore(before)
    }

    @Test
    fun `should bring back the known network without a report`() {
        reports.report(old)
        refused()
        assertSame(old, reports.current)
    }

    @Test
    fun `should keep a newer network`() {
        reports.report(old)
        refused { reports.report(new) }
        assertSame(new, reports.current)
    }

    @Test
    fun `should keep that there is no network`() {
        reports.report(old)
        refused { reports.report(null) }
        assertNull(reports.current)
    }

    @Test
    fun `should not bring back a network that was forgotten before`() {
        reports.report(old)
        reports.invalidate()
        refused()
        assertNull(reports.current)
    }
}
