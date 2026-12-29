// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A number that is shown in groups while it is typed. `value` has no separators.
FieldInput {
    id: root

    property Grouping grouping: Grouping {}

    function showValue() {
        if (grouping.valueOf(text) !== value)
            text = grouping.shown(value);
    }

    function take(edit: groupedEdit) {
        if (text !== edit.text)
            text = edit.text;
        cursorPosition = edit.caret;
        if (edit.value !== value)
            edited(edit.value);
        showValue();
    }

    function takeTyped() {
        take(grouping.typed(text, cursorPosition));
    }

    Keys.onPressed: event => {
        const plain = !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier));
        if (!plain || readOnly || selectedText !== "")
            return;
        if (event.key === Qt.Key_Backspace)
            take(grouping.erasedBefore(text, cursorPosition));
        else if (event.key === Qt.Key_Delete)
            take(grouping.erasedAfter(text, cursorPosition));
        else
            return;
        event.accepted = true;
    }
}
