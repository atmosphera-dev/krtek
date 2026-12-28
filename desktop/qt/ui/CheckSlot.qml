// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// The place of the check mark. It stays when the mark is on another row.
Item {
    id: root

    required property bool checked

    implicitWidth: 24
    implicitHeight: 24

    Icon {
        visible: root.checked
        glyph: "check"
        color: Theme.hatYellow
    }
}
