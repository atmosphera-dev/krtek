// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// Asks before the changes on a page are lost, whichever way the user leaves it.
ConfirmDialog {
    id: root

    required property LeaveQuestion question

    shown: question.asking
    title: Tr.now.text("local-network-rules-feature", "Discard changes?")
    cancelText: Tr.now.text("local-network-rules-feature", "Keep editing")
    confirmText: Tr.now.text("local-network-rules-feature", "Discard")
    destructive: true
    onCancelRequested: question.keepEditing()
    onConfirmed: question.discard()
}
