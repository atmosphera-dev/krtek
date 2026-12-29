// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Its settings, or their first setup, or their repair in two steps.
EditorPage {
    id: root

    required property SplitDnsController controller

    editor: controller
    title: controller.step === Networks.SplitDnsStep.Rule
        ? (controller.isNewRule ? Tr.now.text("local-network-rules-feature", "Add rule") : Tr.now.text("local-network-rules-feature", "Edit rule"))
        : controller.step === Networks.SplitDnsStep.Editor && !controller.turnsOn ? Tr.now.text("split-dns-feature", "Edit Split DNS")
        : Tr.now.text("split-dns-feature", "Split DNS")
    hasFooter: controller.step === Networks.SplitDnsStep.Editor || controller.step === Networks.SplitDnsStep.Rule
    saveText: controller.step === Networks.SplitDnsStep.Rule ? Tr.now.text("", "Next") : Tr.now.text("split-dns-feature", "Save")

    Loader {
        Layout.fillWidth: true
        sourceComponent: root.controller.step === Networks.SplitDnsStep.Summary ? summary
            : root.controller.step === Networks.SplitDnsStep.Editor ? fields
            : root.controller.step === Networks.SplitDnsStep.Rule ? rule
            : root.controller.step === Networks.SplitDnsStep.NeedsConnection ? setup
            : root.controller.step === Networks.SplitDnsStep.Unavailable ? unavailable
            : null
        // A step opens like a page.
        onLoaded: {
            if (root.activeFocus) {
                root.contentY = 0;
                root.takeFocus();
            }
        }
    }

    Component {
        id: summary

        SplitDnsSummary {
            page: root.controller.state
            onSwitchRequested: on => root.controller.switchTo(on)
            onEditRequested: root.controller.openEditor()
        }
    }

    Component {
        id: fields

        ColumnLayout {
            spacing: Theme.groupGap

            SplitDnsFields {
                form: root.controller.form
                turnsOn: root.controller.turnsOn
                opensLocalRules: true
                onLocalRulesRequested: root.controller.openLocalRules()
            }

            Note {
                visible: root.controller.savesRule
                text: Tr.now.text("split-dns-feature", "Saving adds the local network rule and updates Split DNS together.")
            }
        }
    }

    Component {
        id: rule

        RuleFields {
            form: root.controller.ruleForm
            onShowRequested: item => root.show(item)
        }
    }

    Component {
        id: setup

        SplitDnsSetup {
            Layout.minimumHeight: root.bodyHeight
            height: Math.max(implicitHeight, root.bodyHeight)
            repairing: root.controller.state.isRepairing
            onImportRequested: root.controller.importTunnel()
            onRuleRequested: root.controller.addRule()
        }
    }

    Component {
        id: unavailable

        Note {
            text: root.controller.state.warning
            color: Theme.nosePink
        }
    }
}
