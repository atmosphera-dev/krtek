// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

EditorPage {
    id: root

    required property RuleController controller

    editor: controller
    title: controller.isNew ? Tr.now.text("local-network-rules-feature", "Add rule")
        : Tr.now.text("local-network-rules-feature", "Edit rule")
    saveText: Tr.now.text("local-network-rules-feature", "Save rule")

    RuleFields {
        form: root.controller.form
        onShowRequested: item => root.show(item)
    }
}
