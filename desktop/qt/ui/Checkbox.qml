// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// It shows the state that it is given.
BaseButton {
    id: root

    required property bool on

    signal changeRequested(on: bool)

    implicitWidth: implicitContentWidth
    implicitHeight: implicitContentHeight
    padding: 0
    opacity: enabled ? 1 : Theme.dimmed
    Accessible.role: Accessible.CheckBox
    Accessible.checkable: true
    Accessible.checked: on
    onClicked: changeRequested(!on)
    // Without this, Qt 6.8 sets a property instead of pressing it.
    Accessible.onToggleAction: click()

    contentItem: RowLayout {
        spacing: 8

        CheckMark { on: root.on }

        UiText {
            Layout.fillWidth: true
            look: Theme.title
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
