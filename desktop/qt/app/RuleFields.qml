// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The fields of a rule, on its own page and as a step of repairing split DNS.
ColumnLayout {
    id: root

    required property RuleForm form

    // Something that has just been answered may be out of sight.
    signal showRequested(item: Item)

    Layout.fillWidth: true
    spacing: Theme.groupGap

    Section {
        FilledField {
            label: Tr.now.text("local-network-rules-feature", "Name")
            value: root.form.state.name
            onEdited: text => root.form.setName(text)
        }

        RepeatedFields {
            rows: root.form.ranges
            label: Tr.now.text("local-network-rules-feature", "Local range")
            placeholder: "192.168.1.0/24"
            addText: Tr.now.text("wireguard-tunnel-feature", "Add range")

            function removeText(position: int): string {
                return Tr.now.text("wireguard-tunnel-feature", "Remove range %(position)d", { position: position });
            }
        }

        InkNote {
            text: Tr.now.text("local-network-rules-feature", "Use local ranges such as 192.168.1.0/24. Separate ranges with commas.")
        }
    }

    Section {
        PlainHeading {
            text: Tr.now.text("local-network-rules-feature", "Wi-Fi names (optional)")
        }

        Repeater {
            id: names

            model: root.form.wifiNames

            WifiNameEntry {}
        }

        TextAction {
            id: addName

            text: Tr.now.text("local-network-rules-feature", "Add Wi-Fi name")
            enabled: root.form.state.canAddWifiName
            onClicked: root.form.addWifiName()
        }

        InkNote {
            text: Tr.now.text("local-network-rules-feature", "Match names exactly, including spaces. Leave empty for any network.")
        }

        TextAction {
            text: Tr.now.text("local-network-rules-feature", "Use connected Wi-Fi")
            // It can add a field that moves the answer out of sight. An answer that comes later stays where
            // it is.
            onClicked: {
                root.form.useConnectedWifi();
                Qt.callLater(root.showRequested, answer);
            }
        }

        // The answer can come later, so its place is always there. The longest one takes two lines in a
        // narrow window.
        LiveNote {
            id: answer

            Layout.minimumHeight: (Theme.compact ? 2 : 1) * look.lineHeight
            text: root.form.state.wifiText
            color: Theme.ink
        }
    }

    Group {
        SwitchRow {
            title: Tr.now.text("local-network-rules-feature", "Enable rule")
            wraps: true
            on: root.form.state.isEnabled
            onChangeRequested: on => root.form.setEnabled(on)
        }
    }

    // The name that takes the place of a removed one, or the last one, or the button that adds one.
    function focusNameAt(position: int) {
        const next = names.itemAt(Math.min(position, names.count - 1)) as WifiNameEntry;
        if (next)
            next.focusInput();
        else
            addName.forceActiveFocus(Qt.TabFocusReason);
    }

    component WifiNameEntry: ColumnLayout {
        id: entry

        required property int index
        required property string key
        required property string text

        function focusInput() {
            field.focusInput();
        }

        Layout.fillWidth: true
        spacing: Theme.sectionGap

        FilledField {
            id: field

            label: Tr.now.text("local-network-rules-feature", "Wi-Fi name")
            value: entry.text
            onEdited: text => root.form.typeWifiName(entry.key, text)
        }

        TextAction {
            text: Tr.now.text("local-network-rules-feature", "Remove Wi-Fi name")
            onClicked: {
                const position = entry.index;
                root.form.removeWifiName(entry.key);
                root.focusNameAt(position);
            }
        }
    }
}
