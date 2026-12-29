// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// A page with Cancel and Save at the bottom, which asks before changes are lost.
PageFrame {
    id: root

    // `controller` of the page
    required property EditorController editor
    property string saveText: Tr.now.text("", "Save")
    // Cancel and Save, for a page that has steps without them.
    property bool hasFooter: true

    // A page with steps declares this function again.
    function save() {
        editor.save();
    }

    locked: editor.isSaving

    footer: EditorFooter {
        visible: root.hasFooter
        cancelText: Tr.now.text("", "Cancel")
        saveText: root.saveText
        errorText: root.editor.errorText
        canSave: root.editor.canSave
        onCancelRequested: root.editor.cancel()
        onSaveRequested: root.save()
    }

    DiscardQuestion {
        question: root.editor.question
    }
}
