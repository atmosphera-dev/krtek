// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// An option that can be chosen together with others.
BaseRow {
    id: root

    required property bool on

    signal changeRequested(on: bool)

    level: 1
    leftPadding: 33
    rightPadding: 17
    implicitHeight: Math.max(Theme.rowHeight, implicitContentHeight + 10)
    RovingStop.selected: false
    holdsState: true
    checked: on
    Accessible.role: Accessible.CheckBox
    onClicked: changeRequested(!on)
    // Without this, Qt 6.8 sets a property instead of pressing it.
    Accessible.onToggleAction: click()

    contentItem: RowLayout {
        spacing: 8
        opacity: root.enabled ? 1 : 0.4

        CheckMark { on: root.on }

        UiText {
            Layout.fillWidth: true
            look: Theme.title
            text: root.text
            wrapMode: Text.Wrap
            Accessible.ignored: true
        }
    }
}
