// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

EditorPage {
    id: root

    required property SplitDnsEditorController controller

    editor: controller
    title: controller.turnsOn ? Tr.now.text("split-dns-feature", "Split DNS")
        : Tr.now.text("split-dns-feature", "Edit Split DNS")
    saveText: Tr.now.text("split-dns-feature", "Save")

    SplitDnsFields {
        form: root.controller.form
        turnsOn: root.controller.turnsOn
        opensLocalRules: true
        onLocalRulesRequested: root.controller.openLocalRules()
    }
}
