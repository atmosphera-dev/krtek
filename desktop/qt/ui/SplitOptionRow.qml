// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// An option with a page of its own behind a second button. Right goes to that button, and Left back.
FocusScope {
    id: root

    required property string text
    property string subtitle: ""
    property string description: subtitle
    property bool selected: false
    // For screen readers.
    required property string openText

    signal chosen
    signal openRequested

    Layout.fillWidth: true
    implicitWidth: line.implicitWidth
    implicitHeight: line.implicitHeight
    RovingStop.selected: selected
    // Next time it starts with the option again.
    onActiveFocusChanged: {
        if (!activeFocus)
            option.focus = true;
    }

    RowLayout {
        id: line

        anchors.fill: parent
        spacing: 1

        BaseButton {
            id: option

            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitWidth: implicitContentWidth + leftPadding + rightPadding
            implicitHeight: Math.max(Theme.rowHeight, implicitContentHeight + 10)
            leftPadding: 33
            rightPadding: 8
            focus: true
            focusPolicy: Qt.ClickFocus
            text: root.text
            description: root.description
            Accessible.role: Accessible.ListItem
            Accessible.selectable: true
            Accessible.selected: root.selected
            onClicked: root.chosen()
            Keys.onRightPressed: open.forceActiveFocus(Qt.TabFocusReason)

            contentItem: OptionLabel {
                text: root.text
                subtitle: root.subtitle
                selected: root.selected
                opacity: root.enabled ? 1 : 0.4
            }

            background: RowFrame {
                place: root.RowPlace
                level: 1
                hovered: option.hovered
                pressed: option.down
                topRightRadius: 0
                bottomRightRadius: 0

                FocusRing {
                    visible: option.visualFocus
                    gap: -2
                }
            }
        }

        BaseButton {
            id: open

            Layout.fillHeight: true
            implicitWidth: 48
            focusPolicy: Qt.ClickFocus
            text: root.openText
            onClicked: root.openRequested()
            Keys.onLeftPressed: option.forceActiveFocus(Qt.TabFocusReason)

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    glyph: "icon-chevron-right"
                    color: Theme.ink
                    opacity: root.enabled ? 1 : 0.4
                }
            }

            background: RowFrame {
                place: root.RowPlace
                level: 1
                hovered: open.hovered
                pressed: open.down
                topLeftRadius: 0
                bottomLeftRadius: 0

                FocusRing {
                    visible: open.visualFocus
                    gap: -2
                }
            }
        }
    }
}
