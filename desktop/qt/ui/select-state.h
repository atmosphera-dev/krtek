// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QBasicTimer>
#include <QObject>
#include <QVariant>
#include <qqmlregistration.h>

namespace krtek::ui {

// A list of choices in a row. The keys choose right away, without opening it: the arrows, Home and End, and
// the first letters of a choice.
class SelectState : public QObject {
    Q_OBJECT
    QML_ELEMENT
    // Each is an object with a `value` and a `text`.
    Q_PROPERTY(QVariantList options MEMBER m_options WRITE setOptions NOTIFY changed FINAL)
    Q_PROPERTY(QVariant value MEMBER m_value WRITE setValue NOTIFY changed FINAL)
    Q_PROPERTY(int selected READ selected NOTIFY changed FINAL)
    Q_PROPERTY(QString text READ text NOTIFY changed FINAL)

public:
    using QObject::QObject;

    void setOptions(const QVariantList &options);
    void setValue(const QVariant &value);
    // -1 when no option has the value.
    int selected() const;
    QString text() const;

    // Whether the key was about it. `typed` is what it writes.
    Q_INVOKABLE bool press(int key, const QString &typed);
    Q_INVOKABLE void select(int index);

signals:
    void changed();
    void chosen(const QVariant &value);

protected:
    void timerEvent(QTimerEvent *event) override;

private:
    QStringList texts() const;

    QVariantList m_options;
    QVariant m_value;
    // The letters that were typed one after the other.
    QString m_search;
    QBasicTimer m_searchEnd;
};

} // namespace krtek::ui
