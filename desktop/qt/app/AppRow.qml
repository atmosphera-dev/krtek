// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// An app of this computer. A long name takes a second line.
BaseRow {
    id: root

    required property string key
    required property string name
    required property url picture
    required property bool hasWarning
    // It says why it can't be started, so it can still be pressed.
    required property bool isDimmed

    text: name
    rightPadding: hasWarning ? 12 : 8
    verticalSpace: 10
    // The line above it comes on top of that.
    implicitHeight: Math.max(Theme.rowHeight - verticalSpace, implicitContentHeight + bottomPadding) + topPadding

    contentItem: RowLayout {
        spacing: 8

        // Without a picture its place stays empty.
        Item {
            implicitWidth: 35
            implicitHeight: 35
            opacity: root.isDimmed ? 0.6 : 1

            Image {
                anchors.fill: parent
                source: root.picture
                sourceSize: Qt.size(35, 35)
                fillMode: Image.PreserveAspectFit
                asynchronous: true
            }
        }

        UiText {
            Layout.fillWidth: true
            look: Theme.body
            text: root.name
            wrapMode: Text.Wrap
            opacity: root.isDimmed ? 0.6 : 1
            Accessible.ignored: true
        }

        Icon {
            visible: root.hasWarning
            glyph: "icon-alert-circle"
            color: root.isDimmed ? Theme.nosePink : Theme.hatYellow
        }
    }
}
