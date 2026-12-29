// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A page: a title that stays, a body that scrolls, and at the bottom what belongs to the whole page.
Page {
    id: root

    // At the right end of the title.
    property alias actions: actions.data
    default property alias body: column.data
    property alias footer: footer.data
    // For a page with steps that have no footer.
    property bool hasFooter: true
    // Stays between the title and the body.
    property alias header: header.data
    property alias contentY: scroll.contentY
    // What the body can have without scrolling, to put something in the middle of it.
    readonly property real bodyHeight: scroll.height - 20
    // While something is saved, nothing can be changed. It doesn't look different.
    property bool locked: false

    // For screen readers and the keyboard, when the page opens.
    function focusTitle() {
        name.forceActiveFocus(Qt.OtherFocusReason);
    }

    function show(item: Item) {
        scroll.show(item);
    }

    titleItem: name
    scrollArea: area
    onLockedChanged: {
        if (locked && scroll.activeFocus)
            focusTitle();
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.pageLeft + 4
            Layout.rightMargin: Theme.pageRight
            Layout.minimumHeight: Theme.titleBarHeight
            Layout.maximumHeight: Theme.titleBarHeight
            spacing: 16

            LineText {
                id: name

                Layout.fillWidth: true
                look: Theme.pageTitle
                text: root.title
                // Tab goes on from here into the page. Without this it would start over in the window.
                activeFocusOnTab: activeFocus
                Accessible.role: Accessible.Heading
                Accessible.name: text
                Accessible.focusable: true
            }

            RowLayout {
                id: actions

                spacing: 24
                visible: children.length > 0
            }
        }

        ColumnLayout {
            id: header

            Layout.fillWidth: true
            // A layout in a layout takes all of the height that it can get.
            Layout.fillHeight: false
            Layout.topMargin: 4
            Layout.bottomMargin: 12
            Layout.leftMargin: Theme.pageLeft
            Layout.rightMargin: Theme.pageRight
            visible: children.length > 0
        }

        FocusScope {
            id: scroll

            property alias contentY: area.contentY

            function show(item: Item) {
                area.show(item);
            }

            Layout.fillWidth: true
            Layout.fillHeight: true
            onActiveFocusChanged: {
                if (activeFocus && root.locked)
                    root.focusTitle();
            }

            ScrollArea {
                id: area

                anchors.fill: parent
                contentHeight: column.y + column.height + 16

                ColumnLayout {
                    id: column

                    x: Theme.pageLeft
                    y: 4
                    width: area.viewWidth - Theme.pageLeft - Theme.pageRight
                    spacing: Theme.groupGap
                }
            }

            MouseArea {
                anchors.fill: parent
                enabled: root.locked
                visible: enabled
                hoverEnabled: true
            }
        }

        ColumnLayout {
            id: footer

            Layout.fillWidth: true
            Layout.fillHeight: false
            Layout.leftMargin: Theme.pageLeft
            Layout.rightMargin: Theme.pageRight
            visible: root.hasFooter && children.length > 0
        }
    }
}
