// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property AppInfoController controller

    title: Tr.now.text("changelog-view", "What’s new")

    ColumnLayout {
        spacing: Theme.sectionGap

        Heading {
            leftPadding: 0
            look: Theme.pageTitle
            text: root.controller.state.version
        }

        BulletList {
            visible: root.controller.changes.length > 0
            spacing: 16
            indent: 21
            pointPlace: Qt.point(5, 8)
            look: Theme.text
            texts: root.controller.changes
        }

        Note {
            visible: root.controller.changes.length === 0
            text: Tr.now.text("changelog-view", "No updates or changes were made in this release for this platform.")
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }
    }
}
