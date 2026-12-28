// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

RowLayout {
    spacing: 24

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        Layout.preferredWidth: 360
        spacing: 16

        ChoiceGroup {
            label: "Conditions"
            value: "all"
            choices: [{ value: "none", title: "Always on" }, { value: "all", title: "On chosen networks", help: "It connects when this device is in one of the networks below, and disconnects elsewhere." }]
        }
        ChoiceGroup { label: "Dimmed"; enabled: false; value: "a"; choices: [{ value: "a", title: "Dimmed" }] }
        ExpandableSection {
            title: "DNS content blockers"
            expanded: true
            SwitchRow { title: "Ads"; on: true; level: 1 }
            SwitchRow { title: "Trackers"; on: false; level: 1 }
        }
        ExpandableSection { title: "Closed"; expanded: false; OptionRow { text: "Not there" } }
    }

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        Layout.preferredWidth: 360
        spacing: 16

        OptionStack {
            title: "Method"
            footer: "Valid ranges: 1-65535"
            headerActions: IconButton { iconName: "info"; text: "Info" }
            OptionRow { text: "Automatic" }
            SplitOptionRow { id: split; text: "Shadowsocks"; subtitle: "Port: Automatic"; openText: "Settings"; selected: true }
            OptionRow { text: "None"; enabled: false }
            InputOptionRow { text: "Custom"; placeholder: "Port"; value: "51820" }
        }
        OptionStack {
            title: "Providers"
            CheckOptionRow { text: "All"; on: true }
            CheckOptionRow { text: "31173"; on: false }
        }
    }

    Component.onCompleted: split.forceActiveFocus(Qt.TabFocusReason)
}
