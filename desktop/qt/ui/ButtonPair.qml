// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Two buttons of the same size. The one that changes nothing is on the left.
RowLayout {
    Layout.fillWidth: true
    Layout.fillHeight: false
    spacing: 12
    uniformCellSizes: true
    // Both are as high as the one with more lines.
    Component.onCompleted: {
        (children[0] as Item).Layout.fillHeight = true;
        (children[1] as Item).Layout.fillHeight = true;
    }
}
