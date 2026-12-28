// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A text of the app, or one from outside. It is never read as markup. It is as high as its lines, also
// when a font for another script is higher than that.
Text {
    property TextStyle look: Theme.text

    font: look.font
    color: Theme.ink
    textFormat: Text.PlainText
    lineHeightMode: Text.FixedHeight
    lineHeight: look.lineHeight
    topPadding: look.leading

    // Not a binding, because Qt lays out the text again for each new padding.
    function fitLines() {
        bottomPadding = lineCount * look.lineHeight - contentHeight - topPadding;
    }

    onContentSizeChanged: fitLines()
    onLineCountChanged: fitLines()
    onLookChanged: fitLines()
    Component.onCompleted: fitLines()
}
