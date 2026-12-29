// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ColumnLayout {
    Carousel {
        Layout.fillWidth: false
        Layout.preferredWidth: 424
        Layout.alignment: Qt.AlignTop
        label: "DAITA"
        current: 1
        slides: [
            Component { Note { text: "First" } },
            Component { Note { text: "The second slide, with a text of more than one line, so that its height can be seen here. The dots are in the middle." } },
            Component { Note { text: "Third" } }
        ]
    }
}
