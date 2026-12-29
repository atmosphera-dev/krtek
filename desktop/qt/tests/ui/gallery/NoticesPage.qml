// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// In slots like those of the window.
GridLayout {
    columns: 2
    columnSpacing: 24
    rowSpacing: 16

    component Slot: Rectangle {
        default property alias notice: slot.data
        Layout.preferredWidth: Theme.compact ? 248 : 296
        Layout.preferredHeight: Theme.noticeHeight
        color: "#101820"
        ColumnLayout { id: slot; width: parent.width }
    }

    Slot { NoticeBox { title: "Out of time"; text: "You have no more VPN time left on this account. Add time to your account."; actionText: "Add time" } }
    Slot { NoticeBox { title: "Internet blocked while connecting"; text: "Nothing leaves this device until the connection is up."; inProgress: true } }
    Slot { NoticeBox { title: "Blocking internet"; marked: true; text: "Turn on Mullvad, or turn off <a href=\"a\">Lockdown mode</a>, to use the internet. More text that is cut in the end, because it is far too long for the four lines that it has here, and there is even more of it."; IconButton { iconName: "icon-cross"; text: "Close"; iconSize: 18; color: Theme.value } } }
    Slot { NoticeBox { title: "Private ranges are not protected, and this title is too long"; titleLines: 2; iconName: "info"; iconColor: Theme.hatYellow; border.color: Theme.edge; text: "Short."; actionText: "Not now"; actionEnabled: false } }
}
