// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

RowLayout {
    spacing: 24

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        spacing: 16

        Group {
            SwitchRow { iconName: "security"; title: "Mullvad"; subtitle: "Connected"; on: true }
            ActionRow { iconName: "place"; title: "Sweden, Gothenburg"; subtitle: "se-got-wg-001"; opensPage: true }
            ActionRow { iconName: "refresh"; title: "Reconnect"; enabled: false }
            ActionRow { iconName: "auto-awesome"; title: "Active features"; value: "3"; opensPage: true }
            ActionRow { iconName: "info"; title: "Connection details"; opensPage: true; focus: true; focusReason: Qt.TabFocusReason }
        }

        Group {
            title: "A card with a title"

            SwitchRow { iconName: "vpn-key"; title: "WireGuard"; subtitle: "Off"; on: false; enabled: false }
            ActionRow { iconName: "alt-route"; title: "Routed ranges"; value: "10.0.0.0/8 and 192.168.178.0/24 and more"; opensPage: true }
            ActionRow { iconName: "description"; title: "A title that is much too long for one row of this card"; subtitle: "And a subtitle that is much too long for one row of this card"; opensPage: true }
        }
    }

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        spacing: 16

        Group {
            SwitchRow { title: "Auto-connect"; on: true; wraps: true }
            SwitchRow { title: "Lockdown mode"; subtitle: "An explanation that takes more than one line, because it says what happens."; on: false; wraps: true }
            SwitchRow { title: "Not available"; subtitle: "Dimmed"; on: true; wraps: true; enabled: false }
        }

        Group {
            ActionRow { title: "Privacy policy"; iconName: "lock"; opensBrowser: true }
            ActionRow { title: "Value at the end"; value: "Last" }
            ValueRow { title: "Relay"; value: "se-got-wg-001 (185.213.154.68)" }
            ValueRow { title: "No value" }
        }

        Note { text: "A note under a card, in as many lines as it needs, because nobody can scroll in it." }
    }
}
