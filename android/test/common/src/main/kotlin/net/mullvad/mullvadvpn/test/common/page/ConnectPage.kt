package net.mullvad.mullvadvpn.test.common.page

import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import androidx.test.uiautomator.waitForStableInActiveWindow
import java.util.regex.Pattern
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.CONNECT_CARD_HEADER_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOCATION_INFO_CONNECTION_IN_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOCATION_INFO_CONNECTION_OUT_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.MAIN_STATUS_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SELECT_LOCATION_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.TOP_BAR_ACCOUNT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.TOP_BAR_SETTINGS_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.test.common.constant.DEFAULT_TIMEOUT
import net.mullvad.mullvadvpn.test.common.constant.VERY_LONG_TIMEOUT
import net.mullvad.mullvadvpn.test.common.extension.findObjectByCaseInsensitiveText
import net.mullvad.mullvadvpn.test.common.extension.findObjectWithTimeout
import net.mullvad.mullvadvpn.test.common.extension.hasObjectWithTimeout

class ConnectPage internal constructor() : Page() {
    private val statusSelector = By.res(MAIN_STATUS_TEST_TAG)
    private val connectSelector = mullvadSwitchThatWill("Connect")
    private val disconnectSelector = mullvadSwitchThatWill("Disconnect")
    private val cancelSelector = mullvadSwitchThatWill("Cancel")
    private val detailsSelector = By.res(CONNECT_CARD_HEADER_TEST_TAG)
    private val wireGuardSelector = By.res("home_tunnel_enabled")
    // Text exist and contains IP address
    private val outIpv4Selector = By.res(LOCATION_INFO_CONNECTION_OUT_TEST_TAG).textContains(".")
    private val outIpv6Selector = By.res(LOCATION_INFO_CONNECTION_OUT_TEST_TAG).textContains(":")

    override fun assertIsDisplayed() {
        uiDevice.findObjectWithTimeout(statusSelector)
    }

    fun clickSettings() {
        uiDevice.findObjectWithTimeout(By.res(TOP_BAR_SETTINGS_BUTTON_TEST_TAG)).click()
    }

    fun clickAccount() {
        uiDevice.findObjectWithTimeout(By.res(TOP_BAR_ACCOUNT_BUTTON_TEST_TAG)).click()
    }

    fun clickSelectLocation() {
        uiDevice.findObjectWithTimeout(By.res(SELECT_LOCATION_BUTTON_TEST_TAG)).click()
    }

    fun clickConnect() {
        uiDevice.findObjectWithTimeout(connectSelector).click()
    }

    fun clickDisconnect() {
        uiDevice.findObjectWithTimeout(disconnectSelector).click()
    }

    fun clickCancel() {
        uiDevice.findObjectWithTimeout(cancelSelector).click()
    }

    fun waitForConnectedLabel(timeout: Long = VERY_LONG_TIMEOUT) {
        waitForStatus("Connected", timeout)
    }

    fun waitForDisconnectedLabel(timeout: Long = VERY_LONG_TIMEOUT) {
        waitForStatus("Disconnected", timeout)
    }

    fun waitForConnectingLabel() {
        waitForStatus("Connecting...", DEFAULT_TIMEOUT)
    }

    fun waitForBlockedLabel(timeout: Long = VERY_LONG_TIMEOUT) {
        waitForStatus("Blocked", timeout)
    }

    /** The name of the selected location, which the location row shows while disconnected. */
    fun selectedLocation(): String =
        uiDevice
            .findObjectWithTimeout(By.res(SELECT_LOCATION_BUTTON_TEST_TAG))
            .findObjects(By.text(Pattern.compile(".+")))
            .map { it.text }
            .single { it != "Location" }

    /**
     * The Mullvad row is one switch, described by what a click on it does. Compose exposes the
     * description of a row with children as a separate child.
     */
    private fun mullvadSwitchThatWill(action: String): BySelector =
        By.res(CONNECT_BUTTON_TEST_TAG).hasDescendant(By.desc(action))

    private fun waitForStatus(status: String, timeout: Long) {
        uiDevice.findObjectWithTimeout(By.res(MAIN_STATUS_TEST_TAG).text(status), timeout)
    }

    /** The active features row lists the names of all features in one text. */
    fun waitForFeatureIndicator(featureIndicator: String) {
        uiDevice.findObjectByCaseInsensitiveText(
            "(.*, )?${Pattern.quote(featureIndicator)}(, .*)?",
            VERY_LONG_TIMEOUT,
        )
    }

    /** Finds a row, scrolling down to it if it is below the visible part of the screen. */
    private fun findRow(selector: BySelector): UiObject2 {
        if (!uiDevice.hasObjectWithTimeout(selector)) {
            uiDevice
                .findObject(By.scrollable(true))
                ?.scrollUntil(Direction.DOWN, Until.hasObject(selector))
        }
        return uiDevice.findObjectWithTimeout(selector, VERY_LONG_TIMEOUT)
    }

    private fun scrollToStatus() {
        uiDevice
            .findObject(By.scrollable(true))
            ?.scrollUntil(Direction.UP, Until.hasObject(statusSelector))
    }

    /** Expands the connection details, reads from them and returns to the top of the screen. */
    private fun <T> readConnectionDetails(read: () -> T): T {
        findRow(detailsSelector).click()
        uiDevice.waitForStableInActiveWindow()
        return read().also { scrollToStatus() }
    }

    /** Extracts the ip address, port and protocol from the connection details. */
    private fun extractInIpInformation(): Triple<String, String, String> {
        val inString = findRow(By.res(LOCATION_INFO_CONNECTION_IN_TEST_TAG)).text

        val splitString = inString.split(" ")
        val ipString = splitString[0].substringBeforeLast(":", "")
        val portString = splitString[0].substringAfterLast(":", "")
        return Triple(ipString, portString, splitString[1])
    }

    /**
     * Extracts the in IPv4 address from the connection details. It is a prerequisite that the
     * connection details are in collapsed state.
     */
    fun extractInIpAddress(): String = readConnectionDetails { extractInIpInformation().first }

    /**
     * Extracts the in IPv4 port from the connection details. It is a prerequisite that the
     * connection details are in collapsed state.
     */
    fun extractInIpPort(): String = readConnectionDetails { extractInIpInformation().second }

    /**
     * Extracts the out IPv4 address from the connection details. It is a prerequisite that the
     * connection details are in collapsed state.
     */
    fun extractOutIpv4Address(): String = readConnectionDetails { findRow(outIpv4Selector).text }

    /**
     * Makes sure the connection details do not have an IPv6 out address. It is a prerequisite that
     * the connection details are in an expanded state.
     */
    fun ensureNoOutIpv6Address() {
        // The IPv6 address would be between these two, so with both visible it can't be off screen.
        findRow(wireGuardSelector)
        uiDevice.findObjectWithTimeout(outIpv4Selector)
        if (uiDevice.hasObjectWithTimeout(outIpv6Selector)) {
            error("Expected to not find an out IPv6 address, but one was found.")
        }
        scrollToStatus()
    }
}
