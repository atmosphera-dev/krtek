// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QVariantList>
#include <qqmlregistration.h>

namespace krtek::ui {

// The words of a text from `Tr.now.styled`, each with its pieces {text, strong}: most words have one, but
// in "<b>Home</b>," the comma is not bold.
class MarkedWords : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString marked READ marked WRITE setMarked NOTIFY changed FINAL)
    Q_PROPERTY(QVariantList words READ words NOTIFY changed FINAL)
    // Without its tags, as a screen reader reads it.
    Q_PROPERTY(QString text READ text NOTIFY changed FINAL)

public:
    using QObject::QObject;

    const QString &marked() const { return m_marked; }
    void setMarked(const QString &marked);
    const QVariantList &words() const { return m_words; }
    const QString &text() const { return m_text; }

signals:
    void changed();

private:
    QString m_marked;
    QVariantList m_words;
    QString m_text;
};

} // namespace krtek::ui
