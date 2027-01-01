// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

PageFrame {
    id: root

    required property AutoConnectController controller

    title: Tr.now.text("", "Auto-connect & Lockdown mode")

    SettingRows {
        id: autoConnect

        footer: Tr.now.text("vpn-settings-view", "Automatically connect to a server when the app launches.")

        SwitchRow {
            title: Tr.now.text("vpn-settings-view", "Auto-connect")
            wraps: true
            on: root.controller.connects
            description: autoConnect.footer
            enabled: root.controller.canConnect
            onChangeRequested: on => root.controller.setConnects(on)
        }
    }

    SettingRows {
        SwitchRow {
            title: Tr.now.text("vpn-settings-view", "Lockdown mode")
            wraps: true
            on: root.controller.lockdownMode
            onChangeRequested: on => root.controller.setLockdownMode(on)

            actions: InfoButton {
                subject: "lock"
                important: 1
                texts: [
                    Tr.now.text("vpn-settings-view", "The difference between the Kill Switch and Lockdown Mode is that the Kill Switch will prevent any leaks from happening during automatic tunnel reconnects, software crashes and similar accidents."),
                    Tr.now.text("vpn-settings-view", "With Lockdown Mode enabled, you must be connected to a Mullvad VPN server to be able to reach the internet. Manually disconnecting or quitting the app will block your connection.")
                ]
            }
        }
    }

    ConfirmDialog {
        shown: root.controller.asksForLockdown
        title: ""
        name: text
        iconName: "icon-info-circle"
        text: Tr.now.text("vpn-settings-view", "Attention: enabling this will always require a Mullvad VPN connection in order to reach the internet.")
        cancelText: Tr.now.text("", "Back")
        confirmText: Tr.now.text("", "Enable anyway")
        destructive: true
        onCancelRequested: root.controller.keepLockdownOff()
        onConfirmed: root.controller.enableLockdown()

        DialogText {
            text: Tr.now.text("vpn-settings-view", "The app’s built-in kill switch is always on. This setting will additionally block the internet if clicking Disconnect or Quit.")
        }
    }
}
