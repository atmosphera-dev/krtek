// SPDX-License-Identifier: GPL-3.0-or-later
import Krtek.Ui

SuccessPage {
    required property SetupFinishedController controller

    title: Tr.now.text("connect-view", "You’re all set!")
    message: Tr.now.text("connect-view", "Go ahead and start using the app to begin reclaiming your online privacy.")
    action: Tr.now.text("connect-view", "Start using the app")
    onContinued: controller.start()
}
