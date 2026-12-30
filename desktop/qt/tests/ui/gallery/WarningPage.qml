// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

ColumnLayout {
    Group {
        ReadingRow { glyph: "device-hub"; text: "Access on other devices" }
        ReadingRow { glyph: "lock"; text: "Recovery" }
    }

    WarningCard {
        title: "This action cannot be undone."
    }

    WarningCard {
        title: "Warning: This action cannot be undone."
        BulletList {
            texts: ["The first consequence.", "The second consequence."]
            pointColor: Theme.nosePink
        }
    }

    Item { Layout.fillHeight: true }
}
