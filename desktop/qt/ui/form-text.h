// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickItem>
#include <QVariantMap>

namespace krtek::ui {

// The text of all fields in `form` that have a `fieldName`, `typed` and `forget()`. For what no property outside of the fields may
// hold, such as keys: it is read once, when it is needed, and the fields are emptied at the end.
class FormText : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QQuickItem *form MEMBER m_form NOTIFY formChanged FINAL)

public:
    using QObject::QObject;

    // By `fieldName`
    Q_INVOKABLE QVariantMap read() const;
    // Also from what the fields could undo.
    Q_INVOKABLE void clear();

signals:
    void formChanged();

private:
    QPointer<QQuickItem> m_form;
};

} // namespace krtek::ui
