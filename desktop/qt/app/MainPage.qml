// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Always the same seven rows. What doesn't apply is dimmed.
Page {
    id: root

    required property MainController controller

    title: "Krtek"
    scrollArea: area

    ScrollArea {
        id: area

        anchors.fill: parent
        contentHeight: Math.max(root.height, groups.implicitHeight + 2 * Theme.mainTop)

        ColumnLayout {
            id: groups

            x: Theme.pageLeft
            y: (area.contentHeight - height) / 2
            width: area.viewWidth - Theme.pageLeft - Theme.pageRight
            spacing: Theme.groupGap

            Group {
                // The names of the two are the same in every language.
                Accessible.name: "Mullvad"

                SwitchRow {
                    iconName: "security"
                    title: "Mullvad"
                    subtitle: root.controller.state.mullvadStatus
                    subtitleColor: Theme.toneColors[root.controller.state.mullvadTone]
                    on: root.controller.state.mullvadOn
                    enabled: root.controller.state.canSwitchMullvad
                    onChangeRequested: on => root.controller.switchMullvad(on)
                }

                ActionRow {
                    iconName: root.controller.state.showsLogIn ? "account-circle" : "place"
                    title: root.controller.state.showsLogIn ? Tr.now.text("", "Log in") : root.controller.state.locationTitle
                    subtitle: root.controller.state.showsLogIn ? "" : root.controller.state.locationSubtitle
                    value: root.controller.state.showsLogIn ? "" : root.controller.state.locationValue
                    Accessible.name: root.controller.state.showsLogIn ? title : root.controller.state.locationName
                    opensPage: true
                    enabled: root.controller.state.canOpenLocation
                    onClicked: root.controller.openLocation()
                }

                ActionRow {
                    iconName: "refresh"
                    title: Tr.now.text("", "Reconnect")
                    enabled: root.controller.state.isLive
                    onClicked: root.controller.reconnect()
                }

                ActionRow {
                    iconName: "auto-awesome"
                    title: Tr.now.text("connect-view", "Active features")
                    value: root.controller.state.features
                    opensPage: true
                    enabled: root.controller.state.isLive
                    onClicked: root.controller.openFeatures()
                }

                ActionRow {
                    iconName: "info"
                    title: Tr.now.text("connect-view", "Connection details")
                    opensPage: true
                    enabled: root.controller.state.isLive
                    onClicked: root.controller.openDetails()
                }
            }

            Group {
                Accessible.name: "WireGuard"

                SwitchRow {
                    iconName: "vpn-key"
                    title: "WireGuard"
                    subtitle: root.controller.state.wireGuardStatus
                    subtitleColor: Theme.toneColors[root.controller.state.wireGuardTone]
                    on: root.controller.state.wireGuardOn
                    enabled: root.controller.state.canSwitchWireGuard
                    onChangeRequested: on => root.controller.switchWireGuard(on)
                }

                ActionRow {
                    iconName: root.controller.state.hasTunnel ? "alt-route" : "add"
                    title: root.controller.state.hasTunnel ? Tr.now.text("home-view", "Routed ranges")
                        : Tr.now.text("home-view", "Add %(wireguard)s tunnel", { wireguard: "WireGuard" })
                    value: root.controller.state.routedRanges
                    opensPage: true
                    onClicked: root.controller.openWireGuard()
                }
            }
        }
    }
}
