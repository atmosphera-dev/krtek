// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

PageFrame {
    id: root

    required property InterfaceController controller

    title: Tr.now.text("user-interface-settings-view", "User interface settings")

    SettingRows {
        id: notifications

        footer: Tr.now.text("user-interface-settings-view", "Enable or disable system notifications. The critical notifications will always be displayed.")

        SwitchRow {
            title: Tr.now.text("user-interface-settings-view", "Notifications")
            wraps: true
            description: notifications.footer
            on: root.controller.notifies
            onChangeRequested: on => root.controller.setNotifies(on)
        }
    }

    SettingRows {
        id: trayIcon

        footer: Tr.now.text("user-interface-settings-view", "Use a monochromatic tray icon instead of a colored one.")

        SwitchRow {
            title: Tr.now.text("user-interface-settings-view", "Monochromatic tray icon")
            wraps: true
            description: trayIcon.footer
            on: root.controller.hasPlainIcon
            onChangeRequested: on => root.controller.setPlainIcon(on)
        }
    }

    SettingRows {
        ActionRow {
            iconName: "icon-language"
            iconSize: Qt.size(16, 19)
            iconGap: 8
            title: Tr.now.text("user-interface-settings-view", "Language")
            wraps: true
            value: root.controller.languageName
            opensPage: true
            onClicked: root.controller.openLanguages()
        }
    }

    SettingRows {
        id: minimized

        visible: root.controller.canStartMinimized
        footer: Tr.now.text("user-interface-settings-view", "Show only the tray icon when the app starts.")

        SwitchRow {
            title: Tr.now.text("user-interface-settings-view", "Start minimized")
            wraps: true
            description: minimized.footer
            on: root.controller.startsMinimized
            onChangeRequested: on => root.controller.setStartsMinimized(on)
        }
    }
}
