// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// What the app and the service send, and to whom. It has to change together with that.
PageFrame {
    id: root

    required property PrivacyPolicyController controller

    title: Tr.now.text("", "Privacy policy")

    ColumnLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 4
        Layout.rightMargin: 4
        spacing: Theme.groupGap

        Paragraph {
            text: Tr.now.text("privacy-policy-view", "Krtek does not track how you use the app and does not automatically upload crash reports or logs. It keeps your settings and diagnostic logs on your computer.")
        }

        Paragraph {
            text: Tr.now.text("privacy-policy-view", "Krtek saves your Mullvad account number on this computer and sends it to Mullvad to sign in and renew access. Krtek also contacts Mullvad to register this device, fetch the server list, and look up your public IP and approximate location. The IP lookup can run while Mullvad is disconnected.")
        }

        Paragraph {
            text: Tr.now.text("privacy-policy-view", "Without Route through Mullvad, a WireGuard tunnel connects directly to the server you set, and a hostname is looked up with your current network’s DNS. With it, the connection and the lookup both go through Mullvad’s tunnel and use that tunnel’s DNS. With split DNS on, matching names are sent only to your chosen split DNS server and fail if it can’t be reached; other names use your usual DNS.")
        }

        Paragraph {
            text: Tr.now.text("privacy-policy-view", "Report a problem in Settings opens a blank GitHub issue. A report started elsewhere in the app opens GitHub with your text, the app version and your operating system filled in, before you post it. Logs are never attached; you can share them separately. Leave private details out of anything you share.")
        }

        Paragraph {
            text: Tr.now.text("privacy-policy-view", "Krtek is open source. Its code is on GitHub.")
        }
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
}
