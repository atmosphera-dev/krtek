// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Something saved, such as an account number. It can be used, or forgotten with the cross.
Rectangle {
    id: root

    required property string text
    // For screen readers.
    property string name: text
    required property string removeText

    signal chosen
    signal removeRequested

    implicitWidth: line.implicitWidth + 2
    implicitHeight: 48
    radius: Theme.radius
    color: Theme.panel
    border.color: Theme.edge

    RowLayout {
        id: line

        anchors.fill: parent
        anchors.margins: 1
        spacing: 0

        BaseButton {
            id: use

            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitWidth: implicitContentWidth + leftPadding + rightPadding
            leftPadding: 16
            rightPadding: 12
            text: root.name
            opacity: enabled ? 1 : Theme.dimmed
            onClicked: root.chosen()

            contentItem: Item {
                implicitWidth: number.implicitWidth

                LineText {
                    id: number

                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width
                    look: Theme.savedAccount
                    text: root.text
                    color: use.hovered ? Theme.hatYellow : Theme.ink
                    Accessible.ignored: true
                }
            }

            background: Item {
                FocusRing {
                    visible: use.visualFocus
                    gap: -2
                    radius: 15
                }
            }
        }

        BaseButton {
            id: remove

            Layout.fillHeight: true
            implicitWidth: implicitContentWidth + leftPadding + rightPadding
            leftPadding: 12
            rightPadding: 14
            text: root.removeText
            opacity: enabled ? 1 : Theme.dimmed
            onClicked: root.removeRequested()

            contentItem: Item {
                implicitWidth: 20

                Icon {
                    anchors.centerIn: parent
                    glyph: "close"
                    size: 20
                    color: remove.hovered ? Theme.hatYellow : Theme.ink
                }
            }

            background: Item {
                FocusRing {
                    visible: remove.visualFocus
                    gap: -2
                    radius: 15
                }
            }
        }
    }
}
