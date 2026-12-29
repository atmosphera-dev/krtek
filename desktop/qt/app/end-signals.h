// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QSocketNotifier>

namespace krtek::app {

// SIGINT and SIGTERM ask the app to end: Ctrl+C, the end of the session, and the packages when they
// remove the app. A second one ends it at once. There can be only one object of this class.
class EndSignals : public QObject {
    Q_OBJECT

public:
    explicit EndSignals(QObject *parent = nullptr);
    ~EndSignals() override;

signals:
    void received();

private:
    void read();

    QSocketNotifier m_arrivals{QSocketNotifier::Read};
};

} // namespace krtek::app
