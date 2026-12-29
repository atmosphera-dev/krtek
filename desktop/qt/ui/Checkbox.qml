// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// It shows the state that it is given.
BaseButton {
    id: root

    required property bool on
    property TextStyle look: Theme.title
    property int gap: 8

    signal changeRequested(on: bool)

    implicitWidth: implicitContentWidth
    implicitHeight: implicitContentHeight
    padding: 0
    opacity: enabled ? 1 : Theme.dimmed
    holdsState: true
    checked: on
    Accessible.role: Accessible.CheckBox
    onClicked: changeRequested(!on)
    // Without this, Qt 6.8 sets a property instead of pressing it.
    Accessible.onToggleAction: click()

    contentItem: RowLayout {
        spacing: root.gap

        CheckMark { on: root.on }

        UiText {
            Layout.fillWidth: true
            look: root.look
            text: root.text
            wrapMode: Text.Wrap
            Accessible.ignored: true
        }
    }

    background: Item {
        FocusRing {
            visible: root.visualFocus
            innerRadius: 2
        }
    }
}
