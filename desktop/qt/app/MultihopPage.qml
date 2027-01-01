// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property RelayChoiceController controller

    title: Tr.now.text("wireguard-settings-view", "Multihop")
    places: ({ "multihop-setting": mode })

    ColumnLayout {
        spacing: 24

        PictureSlide {
            picture: "multihop"
            caption: Tr.now.text("wireguard-settings-view", "Multihop routes your traffic into one WireGuard server and out another, making it harder to trace. This results in increased latency but increases anonymity online.")
        }

        OptionStack {
            id: mode

            title: Tr.now.text("wireguard-settings-view", "Mode")

            Repeater {
                // In the order of `settings::Multihop`.
                model: [
                    Tr.now.text("wireguard-settings-view", "When needed"),
                    Tr.now.text("wireguard-settings-view", "Always"),
                    Tr.now.text("wireguard-settings-view", "Never")
                ]

                OptionRow {
                    required property int index
                    required property string modelData

                    text: modelData
                    selected: index === root.controller.multihop
                    enabled: root.controller.canChange
                    onClicked: root.controller.setMultihop(index)
                }
            }
        }
    }
}
