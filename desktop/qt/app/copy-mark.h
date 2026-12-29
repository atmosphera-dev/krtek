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
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool copied READ isCopied NOTIFY changed)

public:
    explicit CopyMark(QObject *parent = nullptr);

    bool isCopied() const { return m_shown.isActive(); }
    void copy(const QString &text);

signals:
    void changed();

private:
    QTimer m_shown{this};
};

} // namespace krtek::app
