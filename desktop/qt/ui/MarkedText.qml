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
    Accessible.name: spokenText
    // Qt lists the links of a text as elements of their own. For a link in a line that is cut off that ends the
    // app (QTextLine::y() without a line). So `link` stands for the whole text.
    Accessible.ignored: hasLink

    PlainText {
        id: plain

        marked: root.marked ? root.text : ""
    }

    HoverHandler {
        cursorShape: root.hoveredLink === "" ? Qt.ArrowCursor : Qt.PointingHandCursor
    }

    Item {
        id: link

        objectName: "link"
        anchors.fill: parent
        activeFocusOnTab: root.hasLink
        Accessible.ignored: !root.hasLink
        Accessible.role: Accessible.Link
        Accessible.name: root.spokenText
        Accessible.description: root.linkName
        Accessible.onPressAction: {
            if (root.hasLink)
                root.linkActivated("a");
        }
        Keys.enabled: root.hasLink
        Keys.onReturnPressed: root.linkActivated("a")
        Keys.onEnterPressed: root.linkActivated("a")
        Keys.onSpacePressed: root.linkActivated("a")

        FocusRing {
            visible: link.activeFocus && root.hasLink
            innerRadius: 4
        }
    }
}
