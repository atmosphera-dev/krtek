// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// A text from `Tr.now.styled`, with a link to press. The keyboard reaches the link too. With
// `textFormat: Text.PlainText` it is a text like any other.
UiText {
    id: root

    readonly property bool marked: textFormat === Text.StyledText
    // Without its tags, as it is read to screen readers.
    readonly property string spokenText: marked ? plain.text : text
    readonly property bool hasLink: marked && text.includes("<a ")

    // For screen readers, if the text says too little about where its link goes.
    property string linkName: ""

    textFormat: Text.StyledText
    linkColor: Theme.ink
    wrapMode: Text.Wrap
    activeFocusOnTab: hasLink
    Accessible.role: hasLink ? Accessible.Link : Accessible.StaticText
    Accessible.name: spokenText
    Accessible.description: hasLink ? linkName : ""
    Accessible.onPressAction: {
        if (hasLink)
            linkActivated("a");
    }
    Keys.enabled: hasLink
    Keys.onReturnPressed: linkActivated("a")
    Keys.onEnterPressed: linkActivated("a")
    Keys.onSpacePressed: linkActivated("a")

    PlainText {
        id: plain

        marked: root.marked ? root.text : ""
    }

    HoverHandler {
        cursorShape: root.hoveredLink === "" ? Qt.ArrowCursor : Qt.PointingHandCursor
    }

    FocusRing {
        visible: root.activeFocus && root.hasLink
        innerRadius: 4
    }
}
