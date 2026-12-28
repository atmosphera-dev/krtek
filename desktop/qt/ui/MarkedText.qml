// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A text from `Tr.now.styled`, with a link to press. The keyboard reaches the link too. With
// `textFormat: Text.PlainText` it is a text like any other.
UiText {
    id: root

    readonly property bool marked: textFormat === Text.StyledText
    readonly property bool hasLink: marked && text.includes("<a ")

    textFormat: Text.StyledText
    linkColor: Theme.ink
    wrapMode: Text.Wrap
    activeFocusOnTab: hasLink
    Accessible.role: hasLink ? Accessible.Link : Accessible.StaticText
    Accessible.name: marked ? plain.text : text
    Accessible.onPressAction: linkActivated("a")
    Keys.onReturnPressed: linkActivated("a")
    Keys.onEnterPressed: linkActivated("a")
    Keys.onSpacePressed: linkActivated("a")

    // Reads the text without its tags.
    TextEdit {
        id: source

        visible: false
        textFormat: TextEdit.RichText
        text: root.marked ? root.text : ""
    }

    QtObject {
        id: plain

        readonly property string text: source.getText(0, source.length)
    }

    HoverHandler {
        cursorShape: root.hoveredLink === "" ? Qt.ArrowCursor : Qt.PointingHandCursor
    }

    FocusRing {
        visible: root.activeFocus && root.hasLink
        innerRadius: 4
    }
}
