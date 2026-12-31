// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// One group of conditions. All of its rows are always there, so nothing moves when another network is chosen.
ColumnLayout {
    id: root

    // It counts from 0.
    required property int position
    required property int network
    required property string wifiName
    required property bool hasWifiName
    required property string wifiProblem
    required property string range
    required property string rangeProblem
    required property string rangePlaceholder
    required property string mark
    required property bool markIsProblem
    required property bool hasProblem
    required property string key
    // The conditions are off.
    required property bool dimmed
    // They are off, or being saved.
    required property bool locked
    required property bool removable

    signal networkChosen(network: int)
    signal wifiNameEdited(text: string)
    signal rangeEdited(text: string)
    signal removeRequested

    function focusNetwork() {
        choice.focusButton();
    }

    function focusRemove() {
        removal.forceActiveFocus(Qt.TabFocusReason);
    }

    Layout.fillWidth: true
    spacing: Theme.sectionGap
    Accessible.role: Accessible.Grouping
    Accessible.name: name.text

    UiText {
        Layout.fillWidth: true
        visible: root.position > 0
        look: Theme.strongText
        color: Theme.value
        text: Tr.now.text("wireguard-tunnel-feature", "or")
        horizontalAlignment: Text.AlignHCenter
        opacity: root.dimmed ? Theme.dimmed : 1
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 16
        Layout.rightMargin: 16
        spacing: 8

        UiText {
            id: name

            look: Theme.strongText
            color: Theme.value
            text: Tr.now.text("wireguard-tunnel-feature", "Group %(number)d", { number: root.position + 1 })
            opacity: root.dimmed ? Theme.dimmed : 1
            Accessible.role: Accessible.Heading
        }

        Icon {
            size: 18
            glyph: root.markIsProblem ? "error" : "check"
            color: markText.color
            opacity: root.mark !== "" ? 1 : 0
        }

        LineText {
            id: markText

            Layout.fillWidth: true
            look: Theme.strongText
            color: root.markIsProblem ? Theme.nosePink : Theme.hatYellow
            text: root.mark
            live: true
        }

        IconButton {
            id: removal

            iconName: "close"
            text: Tr.now.text("wireguard-tunnel-feature", "Remove %(name)s", { name: name.text })
            enabled: root.removable
            onClicked: root.removeRequested()
        }
    }

    FormGroup {
        Layout.bottomMargin: 0
        enabled: !root.locked

        SelectRow {
            id: choice

            title: Tr.now.text("wireguard-tunnel-feature", "Network")
            options: [
                { value: Networks.GroupNetwork.Any, text: Tr.now.text("wireguard-tunnel-feature", "Any network") },
                { value: Networks.GroupNetwork.AnyWifi, text: Tr.now.text("wireguard-tunnel-feature", "Any Wi-Fi") },
                { value: Networks.GroupNetwork.Wifi, text: Tr.now.text("wireguard-tunnel-feature", "Wi-Fi with this name") },
                { value: Networks.GroupNetwork.Ethernet, text: Tr.now.text("wireguard-tunnel-feature", "Ethernet") }
            ]
            value: root.network
            onChosen: network => root.networkChosen(network)
        }

        FieldRow {
            title: Tr.now.text("wireguard-tunnel-feature", "Wi-Fi name")
            enabled: root.hasWifiName
            value: root.wifiName
            problemText: root.wifiProblem
            onEdited: text => root.wifiNameEdited(text)
        }

        FieldRow {
            title: Tr.now.text("wireguard-tunnel-feature", "IP range")
            value: root.range
            placeholder: root.rangePlaceholder
            problemText: root.rangeProblem
            onEdited: text => root.rangeEdited(text)
        }
    }
}
