// SPDX-License-Identifier: GPL-3.0-or-later
#include "tray-menu.h"

#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

using desktop::TrayAction;

QVariantMap propertiesOf(const desktop::TrayMenuItem &item) {
    if (item.action == TrayAction::Separator)
        return {{u"type"_s, u"separator"_s}};
    // One underscore would mark the letter behind it.
    return {{u"label"_s, QString(item.text).replace(u'_', u"__"_s)}, {u"enabled"_s, item.enabled}};
}

} // namespace

void TrayMenu::setItems(const QList<desktop::TrayMenuItem> &items) {
    const auto before = std::exchange(m_items, items);
    if (before.size() != items.size()) {
        emit LayoutUpdated(++m_revision, 0);
        return;
    }
    MenuPropertiesList changed;
    for (qsizetype i = 0; i < items.size(); ++i) {
        if (items[i] != before[i])
            changed << MenuProperties{static_cast<int>(i + 1), propertiesOf(items[i])};
    }
    if (!changed.isEmpty())
        emit ItemsPropertiesUpdated(changed, {});
}

// An empty list of names asks for all.
QVariantMap TrayMenu::properties(int id, const QStringList &names) const {
    auto all = id == 0 ? QVariantMap{{u"children-display"_s, u"submenu"_s}}
                       : propertiesOf(m_items.at(id - 1));
    if (!names.isEmpty())
        all.removeIf([&names](const auto &entry) { return !names.contains(entry.key()); });
    return all;
}

void TrayMenu::refuse(const QString &error, const QString &text) {
    if (calledFromDBus())
        sendErrorReply(u"com.canonical.dbusmenu.Error."_s + error, text);
}

uint TrayMenu::GetLayout(int parent, int depth, const QStringList &names, MenuLayout &layout) {
    if (!exists(parent)) {
        refuse(u"InvalidMenuItem"_s, u"Unknown item"_s);
        return m_revision;
    }
    layout = {parent, properties(parent, names), {}};
    if (parent == 0 && depth != 0) {
        for (int id = 1; id <= m_items.size(); ++id)
            layout.children << QDBusVariant(
                QVariant::fromValue(MenuLayout{id, properties(id, names), {}}));
    }
    return m_revision;
}

MenuPropertiesList TrayMenu::GetGroupProperties(const QList<int> &ids, const QStringList &names) {
    MenuPropertiesList found;
    for (int id = 0; id <= m_items.size(); ++id) {
        if (ids.isEmpty() || ids.contains(id))
            found << MenuProperties{id, properties(id, names)};
    }
    return found;
}

QDBusVariant TrayMenu::GetProperty(int id, const QString &name) {
    const auto found = exists(id) ? properties(id) : QVariantMap();
    if (!found.contains(name)) {
        refuse(u"InvalidProperty"_s, u"Unknown item or property"_s);
        return QDBusVariant(QString());
    }
    return QDBusVariant(found.value(name));
}

void TrayMenu::Event(int id, const QString &event, const QDBusVariant &, uint) {
    if (!exists(id))
        return refuse(u"InvalidMenuItem"_s, u"Unknown item"_s);
    if (event != u"clicked" || id == 0)
        return;
    const auto item = m_items.at(id - 1);
    if (item.action == TrayAction::Separator || !item.enabled)
        return;
    // The panel gets its answer first, because an item can end the app.
    QMetaObject::invokeMethod(
        this, [this, item] { emit chosen(int(item.action)); }, Qt::QueuedConnection);
}

QList<int> TrayMenu::EventGroup(const MenuEvents &events) {
    QList<int> unknown;
    for (const auto &event : events) {
        if (exists(event.id))
            Event(event.id, event.event, event.data, event.timestamp);
        else
            unknown << event.id;
    }
    return unknown;
}

// The menu is always up to date.
bool TrayMenu::AboutToShow(int id) {
    if (!exists(id))
        refuse(u"InvalidMenuItem"_s, u"Unknown item"_s);
    return false;
}

QList<int> TrayMenu::AboutToShowGroup(const QList<int> &ids, QList<int> &unknown) {
    for (const int id : ids) {
        if (!exists(id))
            unknown << id;
    }
    return {};
}

} // namespace krtek::app
