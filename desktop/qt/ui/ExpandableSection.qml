// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Rows under a title that opens and closes them. The page decides, so that it can remember it.
Item {
    id: root

    required property string title
    required property bool expanded
    // Off limits, and closed. What explains it can still be pressed.
    property bool usable: true
    // The rows are options: Tab stops at the chosen one, and the arrow keys go from there.
    property bool holdsOptions: false
    default property alias rows: folding.rows
    property alias actions: actions.data

    signal expandRequested(expanded: bool)

    // For the section that the user has been taken to.
    function takeFocus() {
        header.takeFocus();
    }

    function flash() {
        header.flash();
    }

    Layout.fillWidth: true
    implicitWidth: outer.implicitWidth
    implicitHeight: outer.implicitHeight

    RowPlaces {
        container: outer
        outlined: true
    }

    ColumnLayout {
        id: outer

        width: parent.width
        spacing: 1

        BaseRow {
            id: header

            text: root.title
            leftPadding: 17
            rightPadding: 9
            implicitHeight: Math.max(Theme.rowHeight, implicitContentHeight + 10)
            enabled: root.usable
            holdsState: true
            checked: folding.expanded
            Accessible.role: Accessible.Button
            onClicked: root.expandRequested(!root.expanded)

            contentItem: RowLayout {
                id: line

                spacing: 8

                UiText {
                    Layout.fillWidth: true
                    // Room for the actions, which are over the row.
                    Layout.rightMargin: actions.visible ? actions.width + line.spacing : 0
                    look: Theme.title
                    text: root.title
                    wrapMode: Text.Wrap
                    opacity: header.enabled ? 1 : 0.4
                    Accessible.ignored: true
                }

                Icon {
                    id: chevron

                    glyph: folding.expanded ? "icon-chevron-up" : "icon-chevron-down"
                    color: Theme.ink
                    opacity: header.enabled ? 1 : 0.4
                }
            }
        }

        FoldingRows {
            id: folding

            expanded: root.expanded && root.usable
            Accessible.role: root.holdsOptions ? Accessible.List : Accessible.NoRole
            Accessible.name: root.holdsOptions ? root.title : ""
            Keys.onPressed: event => event.accepted = root.holdsOptions && roving.press(event.key)
        }
    }

    RovingFocus {
        id: roving

        container: root.holdsOptions ? folding.list : null
    }

    // Beside the row and not in it, where they would be off limits as well.
    RowLayout {
        id: actions

        anchors.top: parent.top
        anchors.right: parent.right
        anchors.rightMargin: header.rightPadding + chevron.width + line.spacing
        height: header.height
        spacing: 8
        visible: children.length > 0
    }
}
