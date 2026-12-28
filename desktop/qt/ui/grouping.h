// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "field-rows.h"
#include "grouped-text.h"

#include <QObject>
#include <qqmlregistration.h>

namespace krtek::ui {

// The list behind `RepeatedFields`.
struct FieldRowsType {
    Q_GADGET
    QML_FOREIGN(krtek::FieldRows)
    QML_NAMED_ELEMENT(FieldRows)
};

// What a field shows after an edit, and the value without its separators.
class GroupedEdit {
    Q_GADGET
    QML_VALUE_TYPE(groupedEdit)
    Q_PROPERTY(QString value MEMBER value FINAL)
    Q_PROPERTY(QString text MEMBER text FINAL)
    Q_PROPERTY(int caret MEMBER caret FINAL)

public:
    QString value;
    QString text;
    int caret = 0;
};

// How a field groups what is typed into it.
class Grouping : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool letters MEMBER m_letters NOTIFY changed FINAL)
    Q_PROPERTY(QString separator MEMBER m_separator NOTIFY changed FINAL)
    Q_PROPERTY(int maxLength MEMBER m_maxLength NOTIFY changed FINAL)
    Q_PROPERTY(bool endsWithSeparator MEMBER m_endsWithSeparator NOTIFY changed FINAL)

public:
    using QObject::QObject;

    Q_INVOKABLE QString shown(const QString &value) const { return grouped(value, format()); }
    Q_INVOKABLE QString valueOf(const QString &text) const { return ungrouped(text, format()); }
    Q_INVOKABLE krtek::ui::GroupedEdit typed(const QString &text, int caret) const;
    Q_INVOKABLE krtek::ui::GroupedEdit erasedBefore(const QString &text, int caret) const;
    Q_INVOKABLE krtek::ui::GroupedEdit erasedAfter(const QString &text, int caret) const;

signals:
    void changed();

private:
    GroupedFormat format() const;

    bool m_letters = false;
    QString m_separator = QStringLiteral(" ");
    int m_maxLength = 0;
    bool m_endsWithSeparator = false;
};

// Text that is copied elsewhere.
class PastedText : public QObject {
    Q_OBJECT
    QML_ELEMENT

public:
    using QObject::QObject;

    // The text if it has more than one line, and otherwise nothing.
    Q_INVOKABLE QString severalLines() const;
};

} // namespace krtek::ui
