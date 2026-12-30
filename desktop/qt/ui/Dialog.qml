// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// A card over the whole window. It opens and closes with `shown`. Escape and a click outside ask for the
// same as its left button, which changes nothing. Give the content in `body`, and the buttons below it.
T.Popup {
    id: root

    required property bool shown
    required property string title
    // For screen readers.
    property string name: title
    property string iconName: ""
    property color iconColor: Theme.ink
    // For the icons with a wide edge of their own.
    property int iconMargin: 8
    property int buttonMargin: 10
    // Reserve space around short explanations without making that space scroll.
    property real preferredBodyHeight: 0
    property bool busy: false
    default property alias body: body.data
    property alias buttons: buttons.data

    readonly property FocusReturn focusReturn: FocusReturn {}
    // The first control of the dialog, unless it is another one.
    property Item initialFocus: null

    signal cancelRequested

    function follow() {
        if (shown && !opened) {
            const reason = focusReturn.remember(parent);
            open();
            // Not where it was when the dialog was open the last time.
            (initialFocus ?? content.nextItemInFocusChain()).forceActiveFocus(reason);
        }
        if (!shown && visible)
            close();
    }

    parent: T.Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(400, parent ? parent.width - 32 : 400)
    height: Math.min(implicitContentHeight + topPadding + bottomPadding, parent ? parent.height - 32 : 10000)
    topPadding: 23
    leftPadding: 25
    rightPadding: 25
    bottomPadding: 25
    modal: true
    focus: true
    closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutside
    onShownChanged: follow()
    Component.onCompleted: {
        // Qt's item around the content is a dialog without a name for screen readers.
        contentItem.parent.Accessible.ignored = true;
        follow();
    }
    // It closes by itself only when the user wants to leave it.
    onAboutToHide: {
        if (shown)
            cancelRequested();
    }
    // The owner can have a reason to keep it.
    onClosed: {
        focusReturn.giveBack();
        follow();
    }

    enter: PopupEntering {}
    exit: PopupLeaving {}

    T.Overlay.modal: Rectangle {
        color: Theme.scrim

        Behavior on opacity {
            NumberAnimation {
                duration: Theme.dialogMotion
                easing.type: Easing.BezierSpline
                easing.bezierCurve: Theme.ease
            }
        }
    }

    background: Rectangle {
        radius: Theme.radius
        color: Theme.edge
        border.color: Theme.menuEdge
    }

    contentItem: FocusScope {
        implicitHeight: content.implicitHeight
        Accessible.role: Accessible.Dialog
        Accessible.name: root.name

        ColumnLayout {
            id: content

            anchors.fill: parent
            spacing: 12

            Icon {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: root.iconMargin
                visible: root.iconName !== "" && !root.busy
                glyph: root.iconName !== "" ? root.iconName : "info"
                size: 48
                color: root.iconColor
            }

            Spinner {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: root.iconMargin
                visible: root.busy
                size: 48
            }

            UiText {
                Layout.fillWidth: true
                visible: text !== ""
                look: Theme.pageTitle
                text: root.title
                wrapMode: Text.Wrap
                Accessible.role: Accessible.Heading
                Accessible.name: text
            }

            // What doesn't fit into the window can be scrolled. The buttons stay.
            ScrollArea {
                id: area

                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: Math.max(implicitHeight, root.preferredBodyHeight)
                contentHeight: body.implicitHeight
                // The bar is in the padding of the dialog.
                Layout.rightMargin: -gutter
                gutter: 16
                visible: body.children.length > 0

                ColumnLayout {
                    id: body

                    width: parent.width
                    height: Math.max(implicitHeight, area.height)
                    spacing: 12
                }
            }

            ColumnLayout {
                id: buttons

                Layout.fillWidth: true
                Layout.topMargin: root.buttonMargin
                spacing: 8
            }
        }
    }
}
