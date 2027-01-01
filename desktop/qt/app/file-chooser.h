// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "portal-request.h"

#include <functional>

namespace krtek::app {

// What kind of file it is, and the word on the button that takes it. Empty: any, and the usual word.
struct FileQuestion {
    QString acceptText{};
    QString typeName{};
    QString pattern{}; // such as "*.json"
};

// The desktop's own file dialog, through its portal. It opens in the home folder. One at a time.
class FileChooser : public QObject {
    Q_OBJECT

public:
    enum class Outcome { Chosen, Cancelled, NoPortal };
    using Finished = std::function<void(Outcome outcome, const QString &path)>;

    FileChooser(const QDBusConnection &bus, ClaimWindow claimWindow, QObject *parent = nullptr);

    bool isOpen() const { return m_request != nullptr; }
    // Asks for one file. False while another question is open.
    bool open(const Finished &finished, const FileQuestion &question = {});

signals:
    // The desktop's dialog has gone, with or without a file.
    void closed();

private:
    void finish(Outcome outcome, const QString &path = {});

    QDBusConnection m_bus;
    const ClaimWindow m_claimWindow;
    PortalRequest *m_request = nullptr; // while it is open
    Finished m_finished;
};

} // namespace krtek::app
