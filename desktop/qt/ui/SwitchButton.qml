// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A switch by itself, in a row that has more than that. `text` is what it turns on.
BaseButton {
    id: root

    required property bool on
    property bool ringed: true

    signal changeRequested(on: bool)

    function press() {
        forceActiveFocus(Qt.MouseFocusReason);
        click();
    }

    implicitWidth: 52
    implicitHeight: 32
    padding: 0
    holdsState: true
    checked: on
    Accessible.role: Accessible.CheckBox
    onClicked: changeRequested(!on)
    // See SwitchRow.
    Accessible.onToggleAction: click()

    contentItem: SwitchTrack {
        checked: root.on
    }

    background: Item {
        FocusRing {
            visible: root.visualFocus && root.ringed
            innerRadius: parent.height / 2
        }
    }
}
