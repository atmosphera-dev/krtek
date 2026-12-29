// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import Krtek.Ui

Group {
    id: root

    required property var entries

    signal opened(key: string)

    Repeater {
        model: root.entries

        ActionRow {
            required property string key
            required property bool isUsable

            required title
            required iconName
            required subtitle
            required value
            required opensBrowser
            opensPage: !opensBrowser
            enabled: isUsable
            onClicked: root.opened(key)
        }
    }
}
