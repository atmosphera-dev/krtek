// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

Window {
    id: window

    required property url page

    // Of one size, so that a tiling desktop doesn't change it.
    minimumWidth: width
    maximumWidth: width
    minimumHeight: height
    maximumHeight: height
    visible: true
    title: "Krtek gallery"
    color: Theme.background

    Binding {
        target: Theme
        property: "windowSize"
        value: Qt.size(window.width, window.height)
    }

    Loader {
        anchors.fill: parent
        anchors.margins: 16
        source: window.page
        onStatusChanged: {
            if (status === Loader.Error)
                Qt.exit(1);
        }
        focus: true
    }
}
