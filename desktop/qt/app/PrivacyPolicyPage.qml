// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// What the app and the service send, and to whom. It has to change together with that.
PageFrame {
    id: root

    required property PrivacyPolicyController controller

    title: Tr.now.text("", "Privacy policy")

    Paragraph {
        Layout.leftMargin: 4
        Layout.rightMargin: 4
        look: Theme.title
        text: Tr.now.text("privacy-policy-view", "Krtek does not track how you use the app and does not automatically upload crash reports or logs. It keeps your settings and diagnostic logs on your computer.")
    }

    Group {
        Topic {
            glyph: "security"
            paragraph: Tr.now.text("privacy-policy-view", "Krtek saves your Mullvad account number on this computer and sends it to Mullvad to sign in and renew access. Krtek also contacts Mullvad to register this device, fetch the server list, and look up your public IP and approximate location. The IP lookup can run while Mullvad is disconnected.")
        }

        Topic {
            glyph: "vpn-key"
            paragraph: Tr.now.text("privacy-policy-view", "Without Route through Mullvad, a WireGuard tunnel connects directly to the server you set, and a hostname is looked up with your current network’s DNS. With it, the connection and the lookup both go through Mullvad’s tunnel and use that tunnel’s DNS. With split DNS on, matching names are sent only to your chosen split DNS server and fail if it can’t be reached. On networks that pause WireGuard, they can go to the network’s own private DNS server instead, or to your usual DNS if there is none. Other names use your usual DNS.")
        }

        Topic {
            glyph: "bug-report"
            paragraph: Tr.now.text("privacy-policy-view", "The GitHub link on the Report a problem page opens Krtek's public issues in your browser. Krtek doesn't fill in a report or upload your logs.")
        }
    }

    Paragraph {
        Layout.leftMargin: 4
        Layout.rightMargin: 4
        color: Theme.value
        text: Tr.now.text("privacy-policy-view", "Krtek is open source. Its code is on GitHub.")
    }

    ColumnLayout {
        // The texts are in line with the policy.
        Layout.leftMargin: -8
        spacing: Theme.sectionGap

        TextAction {
            text: Tr.now.text("privacy-policy-view", "Krtek on GitHub")
            description: Tr.now.text("accessibility", "Opens externally")
            onClicked: root.controller.openRepository()
        }

        TextAction {
            text: Tr.now.text("privacy-policy-view", "Mullvad’s privacy policy")
            description: Tr.now.text("accessibility", "Opens externally")
            onClicked: root.controller.openMullvadPolicy()
        }
    }

    component Paragraph: SelectableText {
        Layout.fillWidth: true
        look: Theme.body
    }

    // One subject, found by its icon. Its first sentence says what it is about.
    component Topic: ColumnLayout {
        id: topic

        required property string glyph
        required property string paragraph

        Layout.fillWidth: true
        spacing: 0

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            visible: !topic.RowPlace.first
            color: Theme.edge
        }

        IconLine {
            Layout.margins: 16
            glyph: topic.glyph
            columnSpacing: 12

            Paragraph {
                text: topic.paragraph
                strongLength: Tr.now.leadLength(topic.paragraph)
            }
        }
    }
}
