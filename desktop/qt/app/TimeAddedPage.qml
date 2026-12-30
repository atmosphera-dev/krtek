// SPDX-License-Identifier: GPL-3.0-or-later
import Krtek.Ui

SuccessPage {
    required property TimeAddedController controller

    title: Tr.now.text("", "Add time")
    heading: controller.heading
    message: controller.text
    action: Tr.now.text("", "Next")
    onContinued: controller.goOn()
}
