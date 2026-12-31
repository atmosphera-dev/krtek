// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A text that can be selected and copied. It looks like a `UiText`.
TextEdit {
    id: root

    property TextStyle look: Theme.text
    // So many characters at the start are bolder.
    property int strongLength: 0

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

    StrongStart {
        of: root.strongLength > 0 ? root.textDocument : null
        length: root.strongLength
    }
}
