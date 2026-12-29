// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import Krtek.Ui

PageFrame {
    id: root

    required property ActiveFeaturesController controller

    title: Tr.now.text("connect-view", "Active features")

    Group {
        ActionRow {
            visible: root.controller.isEmpty
            title: Tr.now.text("", "None")
            enabled: false
        }

        Repeater {
            model: root.controller

            ActionRow {
                required property int index
                required property string name
                required property bool active

                title: name
                opensPage: true
                enabled: active
                onClicked: root.controller.open(index)
            }
        }
    }
}
