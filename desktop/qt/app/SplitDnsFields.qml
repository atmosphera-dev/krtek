// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The fields of split DNS, in its own editor and in the review of an import.
ColumnLayout {
    id: root

    required property SplitDnsForm form
    // Saving also turns split DNS on.
    property bool turnsOn: false
    // There is a way from here to the local network rules.
    property bool opensLocalRules: false

    signal localRulesRequested

    Layout.fillWidth: true
    spacing: Theme.groupGap

    Section {
        title: Tr.now.text("split-dns-feature", "Domains")

        RepeatedFields {
            rows: root.form.domains
            label: Tr.now.text("split-dns-feature", "Domain")
            placeholder: "home.arpa"
            addText: Tr.now.text("split-dns-feature", "Add domain")

            function removeText(position: int): string {
                return Tr.now.text("split-dns-feature", "Remove domain %(position)d", { position: position });
            }
        }
    }

    Section {
        title: Tr.now.text("split-dns-feature", "DNS server")

        OutlinedField {
            label: Tr.now.text("split-dns-feature", "DNS server IP")
            placeholder: "192.168.1.1"
            value: root.form.state.resolver
            problemText: root.form.state.resolverProblem
            hint: root.form.state.resolverHint
            onEdited: text => root.form.setResolver(text)
        }
    }

    Section {
        title: Tr.now.text("split-dns-feature", "Connection")

        Dropdown {
            label: Tr.now.text("split-dns-feature", "Connection")
            options: root.form.state.paths
            value: root.form.state.path
            placeholder: root.form.state.pathPlaceholder
            onChosen: path => root.form.choosePath(path)
        }

        Note {
            text: root.form.state.pathHelp
        }

        Heading {
            visible: root.form.state.hasRules
            text: Tr.now.text("split-dns-feature", "Local network")
        }

        Dropdown {
            visible: root.form.state.hasRules
            label: Tr.now.text("split-dns-feature", "Local network")
            options: root.form.state.rules
            value: root.form.state.rule
            placeholder: Tr.now.text("split-dns-feature", "Choose a local network")
            enabled: root.form.state.canChooseRule
            onChosen: rule => root.form.chooseRule(rule)
        }

        Repeater {
            model: root.form.state.notes

            Note {
                required property string modelData

                text: modelData
            }
        }

        TextAction {
            visible: root.opensLocalRules && root.form.state.offersLocalRules
            text: Tr.now.text("split-dns-feature", "Edit local rules")
            onClicked: root.localRulesRequested()
        }
    }

    Note {
        text: Tr.now.text("split-dns-feature", "If the server can’t be reached, Krtek won’t ask another DNS server.")
    }

    Note {
        visible: root.turnsOn
        text: Tr.now.text("split-dns-feature", "Save turns on Split DNS.")
    }
}
