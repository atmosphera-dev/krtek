// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A text that can be selected and copied. It looks like a `UiText`.
TextEdit {
    id: root

    property TextStyle look: Theme.text

    font: look.font
    color: Theme.ink
    selectionColor: Theme.hatYellow
    selectedTextColor: Theme.background
    textFormat: TextEdit.PlainText
    wrapMode: TextEdit.Wrap
    readOnly: true
    selectByMouse: true
    topPadding: look.leading + look.metrics.ascent - lines.baseline
    bottomPadding: -topPadding
    Accessible.role: Accessible.StaticText
    Accessible.name: text

    TextLines {
        id: lines

        document: root.textDocument
        height: root.look.lineHeight
    }
}
