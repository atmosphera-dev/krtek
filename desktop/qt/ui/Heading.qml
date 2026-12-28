// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The heading of a section.
UiText {
    Layout.fillWidth: true
    leftPadding: 4
    look: Theme.heading
    wrapMode: Text.Wrap
    Accessible.role: Accessible.Heading
    Accessible.name: text
}
