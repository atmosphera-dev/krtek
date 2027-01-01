// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A text of the app, or one from outside. It is never read as markup. It is as high as its lines, unless
// a letter is higher than its line. So what must not move has a fixed height of its own.
Text {
    property TextStyle look: Theme.text
    // Qt makes room for the highest of all fonts in a line. So letters of another font, such as the Asian
    // ones, would stand lower than others.
    property real sunk: 0
    // Read to screen readers each time it changes, such as a status.
    property bool live: false
    // An error. It is read at once, also when it comes with something else.
    property bool alert: false
    property bool hasOpened: false

    function sinks(): real {
        const above = verticalAlignment === Text.AlignVCenter ? (height - implicitHeight) / 2 : 0;
        return Math.max(0, baselineOffset - topPadding - above - look.metrics.ascent);
    }

    // Not while the font is changing, when only some of these values are new.
    function raise() {
        sunk = sinks();
    }

    function tell() {
        if (visible && text !== "")
            Accessible.announce(alert ? Accessible.name : text, alert ? Accessible.Assertive : Accessible.Polite);
    }

    onTextChanged: {
        if (alert)
            Qt.callLater(tell); // it may only be visible with this text
        else if (live && hasOpened)
            tell();
    }
    onVisibleChanged: {
        if (alert && visible)
            Qt.callLater(tell);
    }
    Component.onCompleted: hasOpened = true

    font: look.font
    color: Theme.ink
    textFormat: Text.PlainText
    lineHeightMode: Text.FixedHeight
    lineHeight: look.lineHeight
    topPadding: look.leading - sunk
    bottomPadding: -topPadding
    // A control that says it in its own name takes it out with `Accessible.ignored`.
    Accessible.role: alert ? Accessible.AlertMessage : Accessible.StaticText
    Accessible.name: text
    onBaselineOffsetChanged: {
        if (Math.abs(sinks() - sunk) > 0.01)
            Qt.callLater(raise);
    }
}
