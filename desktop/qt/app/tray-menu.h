// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/tray-content.h"
#include "tray-types.h"

#include <QDBusContext>
#include <QObject>

namespace krtek::app {

// The menu of the icon in the tray, in the protocol with which a panel asks for it and draws it. It has
// one level, and an item keeps its number for ever.
class TrayMenu : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "com.canonical.dbusmenu")
    Q_PROPERTY(uint Version READ version CONSTANT)
    Q_PROPERTY(QString TextDirection READ textDirection CONSTANT)
    Q_PROPERTY(QString Status READ status CONSTANT)
    Q_PROPERTY(QStringList IconThemePath READ iconThemePath CONSTANT)

public:
    using QObject::QObject;

    void setItems(const QList<desktop::TrayMenuItem> &items);

    uint version() const { return 3; }
    QString textDirection() const { return QStringLiteral("ltr"); }
    QString status() const { return QStringLiteral("normal"); }
    QStringList iconThemePath() const { return {}; }

public slots:
    Q_SCRIPTABLE uint GetLayout(int parent, int depth, const QStringList &names,
                                krtek::app::MenuLayout &layout);
    Q_SCRIPTABLE krtek::app::MenuPropertiesList GetGroupProperties(const QList<int> &ids,
                                                                   const QStringList &names);
    Q_SCRIPTABLE QDBusVariant GetProperty(int id, const QString &name);
    Q_SCRIPTABLE void Event(int id, const QString &event, const QDBusVariant &data, uint timestamp);
    Q_SCRIPTABLE QList<int> EventGroup(const krtek::app::MenuEvents &events);
    Q_SCRIPTABLE bool AboutToShow(int id);
    Q_SCRIPTABLE QList<int> AboutToShowGroup(const QList<int> &ids, QList<int> &unknown);

signals:
    Q_SCRIPTABLE void ItemsPropertiesUpdated(const krtek::app::MenuPropertiesList &changed,
                                             const krtek::app::MenuRemovedList &removed);
    Q_SCRIPTABLE void LayoutUpdated(uint revision, int parent);

    // A `TrayAction`. As a number, because QtDBus looks at each signal of an object on the bus, and warns
    // about types that it does not know.
    void chosen(int action);

private:
    bool exists(int id) const { return id >= 0 && id <= m_items.size(); }
    QVariantMap properties(int id, const QStringList &names = {}) const;
    void refuse(const QString &error, const QString &text);

    // The item at `i` has the number i + 1. The menu itself is 0.
    QList<desktop::TrayMenuItem> m_items;
    uint m_revision = 1;
};

} // namespace krtek::app
