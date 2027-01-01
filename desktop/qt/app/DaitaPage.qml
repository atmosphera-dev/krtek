// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property RelayChoiceController controller

    title: controller.daitaName
    places: ({ "daita-enable-setting": enable })

    ColumnLayout {
        spacing: Theme.compact ? 8 : 16

        Carousel {
            minimumSlideHeight: Theme.compact ? 290 : 368
            spacing: Theme.compact ? 10 : 12
            label: Tr.now.text("accessibility", "DAITA information carousel")

            slides: [
                Component {
                    PictureSlide {
                        picture: "daita-off"
                        pictureText: Tr.now.text("accessibility", "Illustration showing VPN traffic without DAITA")
                        lead: Tr.now.text("wireguard-settings-view", "%(daita)s (%(daitaFull)s) hides patterns in your encrypted VPN traffic.", { daita: root.controller.daitaName, daitaFull: "Defence against AI-guided Traffic Analysis" })
                        explanation: Tr.now.text("wireguard-settings-view", "By using sophisticated AI it’s possible to analyze the traffic of data packets going in and out of your device (even if the traffic is encrypted).")
                        glyph: "error"
                        caption: Tr.now.text("wireguard-settings-view", "Attention: This increases network traffic and will also negatively affect speed, latency, and battery usage. Use with caution on limited plans.")
                    }
                },
                Component {
                    PictureSlide {
                        picture: "daita-on"
                        pictureText: Tr.now.text("accessibility", "Illustration showing VPN traffic with DAITA enabled")
                        lead: Tr.now.text("wireguard-settings-view", "If an observer monitors these data packets, %(daita)s makes it significantly harder for them to identify which websites you are visiting or with whom you are communicating.", { daita: root.controller.daitaName })
                        explanation: Tr.now.text("wireguard-settings-view", "%(daita)s does this by carefully adding network noise and making all network packets the same size.", { daita: root.controller.daitaName })
                        glyph: "alt-route"
                        caption: Tr.now.text("wireguard-settings-view", "Not all of Mullvad's servers are %(daita)s-enabled. Therefore, we use multihop automatically to enable %(daita)s with any server.", { daita: root.controller.daitaName })
                    }
                }
            ]
        }

        SettingRows {
            SwitchRow {
                id: enable

                title: Tr.now.text("", "Enable")
                wraps: true
                on: root.controller.daita
                enabled: root.controller.canChange
                onChangeRequested: on => root.controller.setDaita(on)
            }
        }
    }
}
