// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// While there is neither a tunnel nor a rule to send the questions through. In the middle of its place.
Item {
    id: root

    // Split DNS was set up, but what it used is gone.
    required property bool repairing

    signal importRequested
    signal ruleRequested

    implicitHeight: column.implicitHeight + 48

    ColumnLayout {
        id: column

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.verticalCenter: parent.verticalCenter
        anchors.verticalCenterOffset: -24
        spacing: Theme.sectionGap

        Icon {
            Layout.alignment: Qt.AlignHCenter
            glyph: "storage"
            size: 48
            color: Theme.hatYellow
        }

        Heading {
            Layout.topMargin: 8
            leftPadding: 0
            look: Theme.pageTitle
            horizontalAlignment: Text.AlignHCenter
            text: Tr.now.text("split-dns-feature", "Set up a connection")
        }

        Note {
            Layout.bottomMargin: 12
            look: Theme.body
            horizontalAlignment: Text.AlignHCenter
            text: root.repairing ? Tr.now.text("split-dns-feature", "Your saved Split DNS settings need a connection.")
                : Tr.now.text("split-dns-feature", "Split DNS needs a WireGuard tunnel or a local network rule first.")
        }

        Group {
            ActionRow {
                iconName: "vpn-key"
                title: Tr.now.text("split-dns-feature", "Import WireGuard tunnel")
                opensPage: true
                onClicked: root.importRequested()
            }

            ActionRow {
                iconName: "account-tree"
                title: Tr.now.text("split-dns-feature", "Add local network rule")
                opensPage: true
                onClicked: root.ruleRequested()
            }
        }
    }
}
