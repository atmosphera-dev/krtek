// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QTimer>
#include <qqmlregistration.h>

namespace krtek::app {

// Copies a text, and shows for a moment that it has worked.
class CopyMark : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool copied READ isCopied NOTIFY changed)

public:
    explicit CopyMark(QObject *parent = nullptr);

    bool isCopied() const { return m_shown.isActive(); }
    // Again, the moment starts anew.
    Q_INVOKABLE void copy(const QString &text);
    // Something else is there to be copied.
    Q_INVOKABLE void forget();

signals:
    void changed();

private:
    QTimer m_shown{this};
};

} // namespace krtek::app
