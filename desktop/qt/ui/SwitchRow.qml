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
    property bool dims: wraps
    // In front of the switch, such as a button that explains the setting.
    property alias actions: actions.data

    signal changeRequested(on: bool)

    text: title
    description: subtitle
    implicitHeight: wraps ? Math.max(Theme.rowHeight, implicitContentHeight + topPadding + bottomPadding) : Theme.rowHeight
    verticalSpace: wraps ? 6 : 0
    holdsState: true
    checked: on
    Accessible.role: Accessible.CheckBox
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
            titleLook: root.level === 0 ? Theme.title : Theme.text
            subtitle: root.subtitle
            subtitleColor: root.subtitleColor
            wraps: root.wraps
            opacity: root.enabled || !root.dims ? 1 : Theme.dimmed
        }

        RowLayout {
            Layout.leftMargin: 4
            spacing: 8

            RowLayout {
                id: actions

                spacing: 8
                visible: children.length > 0
            }

            SwitchTrack {
                checked: root.on
            }
        }
    }
}
