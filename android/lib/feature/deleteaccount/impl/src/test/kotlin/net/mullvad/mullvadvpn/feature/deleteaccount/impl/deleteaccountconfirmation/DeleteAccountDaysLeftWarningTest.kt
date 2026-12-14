package net.mullvad.mullvadvpn.feature.deleteaccount.impl.deleteaccountconfirmation

import kotlin.test.assertEquals
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.params.ParameterizedTest
import org.junit.jupiter.params.provider.ValueSource

class DeleteAccountDaysLeftWarningTest {
    @ParameterizedTest
    @ValueSource(ints = [-1, 0])
    fun `fractional days use the remaining time warning`(daysLeft: Int) {
        assertEquals(
            R.string.delete_account_less_than_one_day_warning,
            deleteAccountDaysLeftWarningRes(daysLeft),
        )
    }

    @ParameterizedTest
    @ValueSource(ints = [1, 5])
    fun `whole days use the plural warning`(daysLeft: Int) {
        assertEquals(
            R.plurals.delete_account_days_left_warning,
            deleteAccountDaysLeftWarningRes(daysLeft),
        )
    }
}
