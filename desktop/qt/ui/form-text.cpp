// SPDX-License-Identifier: GPL-3.0-or-later
#include "form-text.h"

namespace krtek::ui {
namespace {

void collectFields(QQuickItem *item, QList<QQuickItem *> &fields) {
    if (!item)
        return;
    if (!item->property("fieldName").toString().isEmpty())
        fields << item;
    for (auto *child : item->childItems())
        collectFields(child, fields);
}

QList<QQuickItem *> fieldsIn(QQuickItem *form) {
    QList<QQuickItem *> fields;
    collectFields(form, fields);
    return fields;
}

} // namespace

QVariantMap FormText::read() const {
    QVariantMap texts;
    for (const auto *field : fieldsIn(m_form))
        texts.insert(field->property("fieldName").toString(), field->property("typed"));
    return texts;
}

void FormText::clear() {
    for (auto *field : fieldsIn(m_form))
        QMetaObject::invokeMethod(field, "forget");
}

} // namespace krtek::ui
