// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The whole row is the switch, as on Android. It shows the state that it is given.
BaseRow {
    id: root

    required property string title
    required property bool on
    property string iconName: ""
    property string subtitle: ""
    property color subtitleColor: Theme.value
    // For the explanation of a setting. What says the state of a connection stays on one line, and it
    // stays readable while the switch is off limits.
    property bool wraps: false

    signal changeRequested(on: bool)

    text: title
    description: subtitle
    implicitHeight: wraps ? Math.max(Theme.rowHeight, implicitContentHeight + 12) : Theme.rowHeight
    topPadding: wraps ? 6 : 0
    bottomPadding: topPadding
    Accessible.role: Accessible.CheckBox
    Accessible.checkable: true
    Accessible.checked: on
    onClicked: changeRequested(!on)
    // Without this, Qt 6.8 sets a property instead of pressing it.
    Accessible.onToggleAction: click()

    contentItem: RowLayout {
        spacing: 10

        Icon {
            visible: root.iconName !== ""
            glyph: visible ? root.iconName : "add"
            color: Theme.hatYellow
        }

        RowTexts {
            Layout.fillWidth: true
            title: root.title
            subtitle: root.subtitle
            subtitleColor: root.subtitleColor
            wraps: root.wraps
            opacity: root.enabled || !root.wraps ? 1 : Theme.dimmed
        }

        SwitchTrack {
            Layout.leftMargin: 4
            checked: root.on
        }
    }
}
