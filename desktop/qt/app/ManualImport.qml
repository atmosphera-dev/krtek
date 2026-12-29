// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Only whether something was typed is remembered, never what.
WireGuardStep {
    id: root

    required property WireGuardController controller

    function save() {
        controller.reviewForm(form.read());
    }

    saveText: Tr.now.text("wireguard-tunnel-feature", "Review configuration")
    firstField: fields.count > 0 ? fields.itemAt(0) : null

    PlainHeading {
        text: Tr.now.text("wireguard-tunnel-feature", "Enter manually")
    }

    ColumnLayout {
        id: column

        Layout.fillWidth: true
        spacing: Theme.sectionGap

        Repeater {
            id: fields

            model: root.controller.manualFields

            FilledField {
                required property var modelData

                label: modelData.label
                secret: modelData.isSecret
                fieldName: modelData.name
                keepsText: true
                readOnly: root.controller.isReading
                onEdited: root.controller.noteForm(form.read())
            }
        }
    }

    ReadingNote {
        reading: root.controller.isReading
    }

    FormText {
        id: form

        form: column
    }

    Connections {
        target: root.controller

        function onFormEnded() {
            form.clear();
        }
    }
}
