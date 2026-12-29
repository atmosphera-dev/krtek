// SPDX-License-Identifier: GPL-3.0-or-later
#include "tr.h"

#include <QJSValue>

namespace krtek::ui {
namespace {

TextArguments fromQml(const QVariant &value) {
    const QVariant plain = value.metaType() == QMetaType::fromType<QJSValue>()
                               ? value.value<QJSValue>().toVariant()
                               : value;
    return plain.typeId() == QMetaType::QVariantList ? TextArguments(plain.toList())
                                                     : TextArguments(plain.toMap());
}

} // namespace

QString Texts::text(const QString &context, const QString &id, const QVariant &arguments) const {
    return formatText(translation(context, id), fromQml(arguments));
}

QString Texts::plural(const QString &context, const QString &one, const QString &many, int number,
                      const QVariant &arguments) const {
    const QString text = m_catalog     ? m_catalog->pluralTranslation(context, one, many, number)
                         : number == 1 ? one
                                       : many;
    const auto given = fromQml(arguments);
    return formatText(text, given.isEmpty() ? TextArguments(QVariantList{number}) : given);
}

QString Texts::styled(const QString &context, const QString &id, const QVariant &arguments) const {
    return formatStyledText(translation(context, id), fromQml(arguments));
}

QString Texts::emphasized(const QString &styled) const {
    return emphasizeBold(styled);
}

QString Texts::translation(const QString &context, const QString &id) const {
    return m_catalog ? m_catalog->translation(context, id) : id;
}

Tr::Tr(QObject *parent) : QObject(parent), m_texts(new Texts(this)) {}

void Tr::setCatalog(const Catalog *catalog) {
    if (m_catalog)
        disconnect(m_catalog, nullptr, this, nullptr);
    m_catalog = catalog;
    m_texts->setCatalog(catalog);
    if (catalog)
        connect(catalog, &Catalog::languageChanged, this, &Tr::nowChanged);
    emit nowChanged();
}

} // namespace krtek::ui
