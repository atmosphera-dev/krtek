// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A font with the height of its lines.
QtObject {
    id: root

    property bool display: false
    property int weight: Font.Normal
    // Qt has no fractions of a pixel for fonts.
    required property int size
    required property real lineHeight
    property bool equalDigits: false
    property real letterSpacing: 0

    // Up to 18 pixels the display font has plainer forms of some letters. Qt always takes those, whatever the
    // size is, unless the feature that chooses them is off.
    readonly property bool ownForms: display && size > 18

    readonly property font font: Qt.font({
        family: display ? "Fraunces" : "Atkinson Hyperlegible Next",
        weight: weight,
        pixelSize: size,
        letterSpacing: letterSpacing,
        // The look of the display font, drawn for its size. The body font has a file for each weight.
        variableAxes: display ? { SOFT: 100, WONK: 1, opsz: size, wght: weight } : {},
        features: ownForms ? { rvrn: 0 } : equalDigits ? { tnum: 1 } : {}
    })

    // Qt puts the text at the top of its line. With this much above it, the letters stand where a browser
    // puts them: in the middle, and on whole pixels.
    readonly property int above: Math.round(metrics.ascent)
    readonly property int below: Math.round(metrics.descent)
    readonly property real leading: Math.floor((lineHeight - above - below) / 2) + above - metrics.ascent

    readonly property FontMetrics metrics: FontMetrics {
        font: root.font
    }
}
