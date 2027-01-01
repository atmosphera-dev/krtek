// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The left column. Everything below the mole has a fixed height, whether there is something to show or
// not. Only the mole gives way in a small window.
Item {
    id: root

    required property FrameController frame

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.sidePadding
        anchors.rightMargin: Theme.sidePadding
        spacing: 0

        Item {
            Layout.fillWidth: true
            Layout.minimumHeight: Theme.titleBarHeight
            Layout.maximumHeight: Theme.titleBarHeight

            UiText {
                anchors.verticalCenter: parent.verticalCenter
                height: look.lineHeight
                visible: !root.frame.showsBack
                look: Theme.wordmark
                // The same in every language.
                text: "Krtek"
                color: Theme.hatYellow
                Accessible.role: Accessible.Heading
                Accessible.name: text
            }

            IconButton {
                anchors.left: parent.left
                anchors.leftMargin: -3
                anchors.verticalCenter: parent.verticalCenter
                visible: root.frame.showsBack
                iconName: "arrow-back"
                iconSize: 26
                text: Tr.now.text("", "Back")
                onClicked: root.frame.goBack()
            }
        }

        Item {
            Layout.fillHeight: true
        }

        Mascot {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            Layout.preferredHeight: Theme.mascotHeight
            Layout.maximumHeight: Theme.mascotHeight
            objectName: "mascot"
            established: root.frame.hero.established
            destination: root.frame.hero.destination
            reducedMotion: Theme.reducedMotion
            Accessible.ignored: true
        }

        LineText {
            id: headline

            // In some languages a short word is wide too.
            readonly property bool isWide: size.advanceWidth > width

            Layout.fillWidth: true
            Layout.topMargin: 4
            Layout.minimumHeight: 44
            Layout.maximumHeight: 44
            objectName: "headline"
            look: root.frame.hero.isLong || isWide ? Theme.longStatus : Theme.status
            text: root.frame.hero.headline
            color: Theme.toneColors[root.frame.hero.tone]
            horizontalAlignment: Text.AlignHCenter
            live: true

            TextMetrics {
                id: size

                font: Theme.status.font
                text: headline.text
            }
        }

        LineText {
            Layout.fillWidth: true
            Layout.minimumHeight: 22
            Layout.maximumHeight: 22
            objectName: "line"
            look: Theme.body
            text: root.frame.hero.line
            color: Theme.value
            horizontalAlignment: Text.AlignHCenter
        }

        NoticeSlot {
            Layout.fillWidth: true
            Layout.minimumHeight: Theme.noticeHeight
            Layout.maximumHeight: Theme.noticeHeight
            frame: root.frame
        }

        Item {
            Layout.fillHeight: true
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: -2
            Layout.minimumHeight: Theme.bottomBarHeight
            Layout.maximumHeight: Theme.bottomBarHeight
            spacing: Theme.gearGap

            IconButton {
                iconName: "settings"
                iconSize: 28
                text: Tr.now.text("", "Settings")
                onClicked: root.frame.openSettings()

                Dot {
                    anchors.top: parent.top
                    anchors.right: parent.right
                    visible: root.frame.hasUpdate
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: pill.implicitHeight

                AccountButton {
                    id: pill

                    width: Math.min(implicitWidth, parent.width)
                    account: root.frame.account
                    onClicked: root.frame.openAccount()
                }
            }
        }
    }
}
