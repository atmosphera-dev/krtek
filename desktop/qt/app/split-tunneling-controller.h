// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/split-tunneling-page.h"
#include "row-list.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// Starts apps that keep out of the tunnel.
class SplitTunnelingController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::desktop::SplitTunnelingPage state READ state NOTIFY changed)
    // Rows of {key, name, picture, hasWarning, isDimmed}
    Q_PROPERTY(QAbstractItemModel *apps READ apps CONSTANT)
    // The user is in the file dialog.
    Q_PROPERTY(bool isChoosing READ isChoosing NOTIFY changed)
    // Its content stays while it closes.
    Q_PROPERTY(bool showsDialog READ showsDialog NOTIFY changed)
    Q_PROPERTY(krtek::desktop::AppDialog dialog READ dialog NOTIFY changed)

public:
    explicit SplitTunnelingController(Session &session);

    const desktop::SplitTunnelingPage &state() const { return m_state; }
    QAbstractItemModel *apps() { return &m_rows; }
    bool isChoosing() const { return m_isChoosing; }
    bool showsDialog() const { return m_showsDialog; }
    const desktop::AppDialog &dialog() const { return m_dialog; }

    Q_INVOKABLE void search(const QString &text);
    // Starts the app of this row, or says what speaks against it.
    Q_INVOKABLE void press(const QString &key);
    Q_INVOKABLE void explainSupport();
    Q_INVOKABLE void closeDialog();
    // The app that the dialog is about.
    Q_INVOKABLE void startAnyway();

    Q_INVOKABLE void chooseFile();
    // For Qt's own dialog.
    Q_INVOKABLE void takeFile(const QUrl &file);
    Q_INVOKABLE void cancelFileDialog();

signals:
    void changed();
    // The desktop has no dialog for files.
    void fileDialogNeeded();

private:
    void update();
    void showNotice(desktop::AppNotice notice, const QString &name = {});
    void start(const std::optional<QStringList> &command);
    void sayNotStarted();

    Session &m_session;
    desktop::SplitTunnelingState m_input;
    desktop::SplitTunnelingPage m_state;
    RowsOf<desktop::AppRow> m_rows;
    bool m_isChoosing = false;
    bool m_showsDialog = false;
    desktop::AppDialog m_dialog;
    std::optional<QStringList> m_askedCommand;
    // An app has not started while the dialog was about something else. The dialog says so next.
    bool m_hasFailedMeanwhile = false;
};

} // namespace krtek::app
