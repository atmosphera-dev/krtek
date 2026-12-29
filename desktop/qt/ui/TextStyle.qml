// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A font with the height of its lines.
QtObject {
    id: root

    property bool display: false
    property int weight: Font.Normal
    required property real size
    required property real lineHeight
    property bool equalDigits: false

    readonly property font font: Qt.font(Object.assign({
        family: display ? "Fraunces" : "Atkinson Hyperlegible Next",
        weight: weight,
        // The look of the display font, drawn for its size.
        variableAxes: display ? { SOFT: 100, WONK: 1, opsz: size, wght: weight } : { wght: weight },
        features: equalDigits ? { tnum: 1 } : {}
    }, size % 1 === 0 ? { pixelSize: size } : { pointSize: size * 0.75 }))

    // Qt puts the text at the top of its line. With this much above it, the letters stand where a browser
    // puts them: in the middle, and on whole pixels.
    readonly property int above: Math.round(metrics.ascent)
    readonly property int below: Math.round(metrics.descent)
    readonly property real leading: Math.floor((lineHeight - above - below) / 2) + above - metrics.ascent

    readonly property FontMetrics metrics: FontMetrics {
        font: root.font
    }
}
