// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Rows under a title that opens and closes them. The page decides, so that it can remember it.
ColumnLayout {
    id: root

    required property string title
    required property bool expanded
    default property alias rows: content.data

    signal expandRequested(expanded: bool)

    Layout.fillWidth: true
    spacing: 0

    RowPlaces {
        container: outer
        outlined: true
    }

    ColumnLayout {
        id: outer

        spacing: 1

        BaseRow {
            id: header

            text: root.title
            leftPadding: 17
            rightPadding: 9
            implicitHeight: Math.max(Theme.rowHeight, implicitContentHeight + 10)
            Accessible.role: Accessible.Button
            Accessible.checkable: true
            Accessible.checked: root.expanded
            onClicked: root.expandRequested(!root.expanded)

            contentItem: RowLayout {
                spacing: 8
                opacity: root.enabled ? 1 : 0.4

                UiText {
                    Layout.fillWidth: true
                    look: Theme.title
                    text: root.title
                    wrapMode: Text.Wrap
                    Accessible.ignored: true
                }

                Icon {
                    glyph: root.expanded ? "icon-chevron-up" : "icon-chevron-down"
                    color: Theme.ink
                }
            }
        }

        Item {
            Layout.fillWidth: true
            implicitWidth: content.implicitWidth
            implicitHeight: root.expanded ? content.implicitHeight : 0
            visible: root.expanded || height > 0
            clip: height < content.implicitHeight

            Behavior on implicitHeight { NumberAnimation { duration: Theme.dialogMotion; easing.type: Easing.OutQuad } }

            ColumnLayout {
                id: content

                width: parent.width
                enabled: root.expanded
                spacing: 1
            }

            RowPlaces {
                container: content
                outlined: true
                continued: true
            }
        }
    }
}
