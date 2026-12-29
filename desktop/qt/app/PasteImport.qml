// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// Leaving drops the text without a question, since it can be pasted again.
WireGuardStep {
    id: root

    required property WireGuardController controller

    function save() {
        controller.reviewText(field.typed);
    }

    saveText: Tr.now.text("wireguard-tunnel-feature", "Review configuration")
    firstField: field

    PlainHeading {
        text: Tr.now.text("wireguard-tunnel-feature", "Paste configuration or link")
    }

    MultilineField {
        id: field

        label: Tr.now.text("wireguard-tunnel-feature", "Configuration or Amnezia link")
        fieldName: "configuration"
        keepsText: true
        readOnly: root.controller.isReading
        onEdited: text => root.controller.noteText(text)
    }

    ReadingNote {
        reading: root.controller.isReading
    }

    FormText {
        id: form

        form: root
    }

    Connections {
        target: root.controller

        function onFormEnded() {
            form.clear();
        }
    }
}
