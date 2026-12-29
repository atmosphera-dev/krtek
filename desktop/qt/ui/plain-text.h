// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <qqmlregistration.h>

namespace krtek::ui {

// A text without its tags and pictures, as a screen reader reads it.
class PlainText : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString marked READ marked WRITE setMarked NOTIFY changed FINAL)
    Q_PROPERTY(QString text READ text NOTIFY changed FINAL)

public:
    using QObject::QObject;

    const QString &marked() const { return m_marked; }
    void setMarked(const QString &marked);
    const QString &text() const { return m_text; }

signals:
    void changed();

private:
    QString m_marked;
    QString m_text;
};

} // namespace krtek::ui
