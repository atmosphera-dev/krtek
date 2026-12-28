// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A text of the app, or one from outside. It is never read as markup. It is as high as its lines, unless
// a letter is higher than its line. So what must not move has a fixed height of its own.
Text {
    property TextStyle look: Theme.text

    font: look.font
    color: Theme.ink
    textFormat: Text.PlainText
    lineHeightMode: Text.FixedHeight
    lineHeight: look.lineHeight
    topPadding: look.leading
    bottomPadding: -look.leading
}
