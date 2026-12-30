// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

PageFrame {
    id: root

    required property AppInfoController controller

    title: Tr.now.text("changelog-view", "What’s new")
    Keys.onPressed: event => event.accepted = root.scrollArea.pageKey(event.key, event.modifiers)

    Group {
        title: root.controller.state.version

        BulletList {
            visible: root.controller.changes.length > 0
            divided: true
            indent: 22
            pointPlace: Qt.point(0, 9)
            look: Theme.compact ? Theme.text : Theme.body
            color: Theme.ink
            pointColor: Theme.hatYellow
            texts: root.controller.changes
        }

        ReadingRow {
            visible: root.controller.changes.length === 0
            glyph: "info"
            textRole: Accessible.StaticText
            text: Tr.now.text("changelog-view", "No updates or changes were made in this release for this platform.")
        }
    }
}
