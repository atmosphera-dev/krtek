// SPDX-License-Identifier: GPL-3.0-or-later
pragma Singleton

import QtQuick

QtObject {
    readonly property color background: "#000000"
    readonly property color ink: "#f5efe6"

    readonly property int windowWidth: 800
    readonly property int windowHeight: 640
    readonly property int smallestWindowWidth: 640
    readonly property int smallestWindowHeight: 480
}
