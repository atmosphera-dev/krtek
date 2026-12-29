// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// A page with Cancel and Save at the bottom, which asks before changes are lost.
PageFrame {
    id: root

    // `controller` of the page
    required property EditorController editor
    property string saveText: Tr.now.text("", "Save")

    // A page with steps declares this function again.
    function save() {
        editor.save();
    }

    locked: editor.isSaving

    footer: EditorFooter {
        cancelText: Tr.now.text("", "Cancel")
        saveText: root.saveText
        errorText: root.editor.errorText
        // The button that was pressed keeps the focus and its look. It does nothing until the end.
        canSave: root.editor.canSave || root.editor.isSaving
        onCancelRequested: root.editor.cancel()
        onSaveRequested: root.save()
    }

    DiscardQuestion {
        question: root.editor.question
    }
}
