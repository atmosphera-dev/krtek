// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property VpnSettingsController controller
    readonly property string customDnsName: Tr.now.text("vpn-settings-view", "Use custom DNS server")
    readonly property string blockersAttention: Tr.now.styled("vpn-settings-view", "Attention: this setting cannot be used in combination with <b>%(customDnsFeatureName)s</b>", { customDnsFeatureName: customDnsName })

    title: Tr.now.text("settings-view", "Mullvad settings")
    // The names are those of the active features.
    places: ({
        "dns-blocker-setting": blockers,
        "custom-dns-settings": customDns,
        "quantum-resistant-setting": quantum,
        "mtu-setting": mtu
    })

    SettingRows {
        SwitchRow {
            title: Tr.now.text("vpn-settings-view", "Launch app on start-up")
            wraps: true
            on: root.controller.launchesApp
            onChangeRequested: on => root.controller.setLaunchesApp(on)
        }
    }

    ColumnLayout {
        spacing: 4

        ExpandableSection {
            id: blockers

            title: Tr.now.text("vpn-settings-view", "DNS content blockers")
            expanded: root.controller.showsBlockers
            usable: root.controller.state.canBlock
            onExpandRequested: expanded => root.controller.showBlockers(expanded)

            actions: InfoButton {
                subject: "block"
                caution: 2
                marked: true
                texts: [
                    Tr.now.styled("vpn-settings-view", "When this feature is enabled it stops the device from contacting certain domains or websites known for distributing ads, malware, trackers and more."),
                    Tr.now.styled("vpn-settings-view", "This might cause issues on certain websites, services, and apps."),
                    root.blockersAttention
                ]
            }

            Repeater {
                model: root.controller.blockers

                SwitchRow {
                    id: blocker

                    required property int index
                    required property bool isOn
                    required property string help

                    required title
                    wraps: true
                    on: isOn
                    level: 1
                    onChangeRequested: on => root.controller.setBlocker(index, on)

                    actions: InfoButton {
                        subject: "error"
                        warning: true
                        visible: blocker.help !== ""
                        texts: [blocker.help]
                    }
                }
            }
        }

        // Always the same height. Otherwise the switch below it would move away from the mouse when it is
        // clicked.
        SteadyText {
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            marked: true
            shown: root.controller.state.canBlock ? 0 : 1
            texts: [
                root.blockersAttention,
                Tr.now.styled("vpn-settings-view", "Disable \"%(customDnsFeatureName)s\" below to activate these settings.", { customDnsFeatureName: root.customDnsName })
            ]
        }
    }

    CustomDnsSection {
        id: customDns

        controller: root.controller
        title: root.customDnsName
    }

    SettingRows {
        id: ipv6

        footer: Tr.now.text("vpn-settings-view", "Enable to allow IPv6 traffic through the tunnel.")

        SwitchRow {
            title: Tr.now.text("vpn-settings-view", "In-tunnel IPv6")
            wraps: true
            description: ipv6.footer
            on: root.controller.state.ipv6
            onChangeRequested: on => root.controller.setIpv6(on)

            actions: InfoButton {
                subject: "language"
                emphasizeTail: 1
                texts: [
                    Tr.now.text("vpn-settings-view", "When this feature is enabled, IPv6 can be used alongside IPv4 in the VPN tunnel to communicate with internet services."),
                    Tr.now.text("vpn-settings-view", "IPv4 is always enabled and the majority of websites and applications use this protocol. We do not recommend enabling IPv6 unless you know you need it.")
                ]
            }
        }
    }

    // Always on. It only says so.
    SettingRows {
        StackHeader {
            id: killSwitch

            title: Tr.now.text("vpn-settings-view", "Kill switch")

            InfoButton {
                subject: "shield"
                splitAt: 1
                important: 1
                texts: [
                    Tr.now.text("vpn-settings-view", "This built-in feature prevents your traffic from leaking outside of the VPN tunnel if your network suddenly stops working or if the tunnel fails, it does this by blocking your traffic until your connection is reestablished."),
                    Tr.now.text("vpn-settings-view", "The difference between the Kill Switch and Lockdown Mode is that the Kill Switch will prevent any leaks from happening during automatic tunnel reconnects, software crashes and similar accidents. With Lockdown Mode enabled, you must be connected to a Mullvad VPN server to be able to reach the internet. Manually disconnecting or quitting the app will block your connection.")
                ]
            }

            SwitchTrack {
                checked: true
                enabled: false
                Accessible.role: Accessible.CheckBox
                Accessible.name: killSwitch.title
                Accessible.checkable: true
                Accessible.checked: true
            }
        }
    }

    SettingRows {
        ActionRow {
            title: Tr.now.text("vpn-settings-view", "Anti-censorship")
            wraps: true
            value: root.controller.state.antiCensorship
            opensPage: true
            onClicked: root.controller.openAntiCensorship()
        }
    }

    SettingRows {
        SwitchRow {
            id: quantum

            title: Tr.now.text("wireguard-settings-view", "Quantum-resistant tunnel")
            wraps: true
            on: root.controller.state.quantumResistant
            onChangeRequested: on => root.controller.setQuantumResistant(on)

            actions: InfoButton {
                subject: "security"
                texts: [
                    Tr.now.text("wireguard-settings-view", "This feature makes the WireGuard tunnel resistant to potential attacks from quantum computers."),
                    Tr.now.text("wireguard-settings-view", "It does this by performing an extra key exchange using a quantum safe algorithm and mixing the result into WireGuard’s regular encryption.")
                ]
            }
        }
    }

    OptionStack {
        title: Tr.now.text("wireguard-settings-view", "Device IP version")

        headerActions: InfoButton {
            subject: "alt-route"
            texts: [
                Tr.now.text("vpn-settings-view", "This feature allows you to choose whether to use only IPv4, only IPv6, or allow the app to automatically decide the best option when connecting to a server."),
                Tr.now.text("vpn-settings-view", "It can be useful when you are aware of problems caused by a certain IP version.")
            ]
        }

        Repeater {
            model: root.controller.state.ipVersions

            OptionRow {
                required property int index
                required property string modelData

                text: modelData
                selected: index === root.controller.state.ipVersion
                enabled: root.controller.state.canChooseIpVersion
                onClicked: root.controller.chooseIpVersion(index)
            }
        }
    }

    SettingRows {
        footer: root.controller.state.mtuHelp

        NumberRow {
            id: mtu

            function isValid(text: string): bool {
                return root.controller.isMtu(text);
            }

            function cleaned(text: string): string {
                return root.controller.digitsOf(text);
            }

            title: Tr.now.text("wireguard-settings-view", "MTU")
            value: root.controller.state.mtu
            placeholder: Tr.now.text("", "Default")
            hint: root.controller.state.mtuHelp
            onChosen: value => root.controller.setMtu(value)

            Connections {
                target: root.controller

                function onMtuNotSaved() {
                    mtu.onNotSaved();
                }
            }
        }
    }

    SettingRows {
        ActionRow {
            title: Tr.now.text("vpn-settings-view", "Server IP override")
            wraps: true
            opensPage: true
            onClicked: root.controller.openOverrides()
        }
    }
}
