// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// A list of ranges or domains, one field for each. There is always one to type in.
ColumnLayout {
    id: root

    required property FieldRows rows
    required property string label
    property string placeholder: ""
    required property string addText

    // For screen readers. The page declares this function again with its own text. It counts from 1.
    function removeText(position: int): string {
        return Tr.now.text("", "Remove") + " " + position;
    }

    Layout.fillWidth: true
    spacing: Theme.sectionGap

    Repeater {
        id: fields

        model: root.rows

        OutlinedField {
            required property int index
            required property var model

            label: root.label
            value: model.text
            placeholder: root.placeholder
            problemText: model.problem
            hint: model.hint
            splitsLines: true
            removeText: root.removeText(index + 1)
            removable: model.removable
            onEdited: text => root.rows.edit(index, text)
            onLinesPasted: (text, start, end) => root.rows.paste(index, text, start, end)
            onRemoveRequested: root.rows.remove(index)
        }
    }

    TextAction {
        iconName: "add"
        text: root.addText
        // Always there, so that it doesn't come and go while typing.
        enabled: root.rows.canAdd
        onClicked: root.rows.add()
    }

    Connections {
        target: root.rows

        function onFocusRequested(position: int) {
            (fields.itemAt(position) as OutlinedField).focusInput();
        }
    }
}
