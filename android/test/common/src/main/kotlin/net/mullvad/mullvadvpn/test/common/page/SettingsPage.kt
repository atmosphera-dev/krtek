package net.mullvad.mullvadvpn.test.common.page

import androidx.test.uiautomator.By
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.Until
import net.mullvad.mullvadvpn.lib.ui.tag.DAITA_CELL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LAZY_LIST_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.MULTIHOP_CELL_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.VPN_SETTINGS_CELL_TEST_TAG
import net.mullvad.mullvadvpn.test.common.extension.findObjectWithTimeout

class SettingsPage internal constructor() : Page() {
    private val settingsSelector = By.text("Settings")
    private val faqAndGuidesSelector = By.text("FAQs & Guides")

    override fun assertIsDisplayed() {
        uiDevice.findObjectWithTimeout(settingsSelector)
    }

    fun clickVpnSettings() {
        uiDevice.findObjectWithTimeout(By.res(VPN_SETTINGS_CELL_TEST_TAG)).click()
    }

    fun clickFaqAndGuides() {
        clickRow(faqAndGuidesSelector)
    }

    fun clickLocalNetworkSharing() = clickRow(By.res("local_network_sharing_entry"))

    private fun clickRow(selector: androidx.test.uiautomator.BySelector) {
        if (!uiDevice.hasObject(selector)) {
            uiDevice
                .findObjectWithTimeout(By.res(LAZY_LIST_TEST_TAG))
                .scrollUntil(Direction.DOWN, Until.hasObject(selector))
        }
        uiDevice.findObjectWithTimeout(selector).click()
    }

    fun clickDaita() {
        uiDevice.findObjectWithTimeout(By.res(DAITA_CELL_TEST_TAG)).click()
    }

    fun clickMultihop() {
        uiDevice.findObjectWithTimeout(By.res(MULTIHOP_CELL_TEST_TAG)).click()
    }
}
