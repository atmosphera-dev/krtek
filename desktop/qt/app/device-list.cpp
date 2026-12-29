// SPDX-License-Identifier: GPL-3.0-or-later
#include "device-list.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::app {

DeviceList::DeviceList(Session &session, QObject *parent)
    : QAbstractListModel(parent), m_session(session) {
    connect(&session.account, &Account::devicesChanged, this, &DeviceList::update);
    connect(&session.account, &Account::changed, this, &DeviceList::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &DeviceList::update);
    update();
}

void DeviceList::update() {
    const auto &account = m_session.account;
    // Nobody is logged in any more. The page keeps what it says until it is gone.
    if (account.number().isEmpty())
        return;
    auto rows =
        account::deviceRows(account.devices(), account.deviceName(), m_removing, m_session.catalog);
    m_current = {};
    if (!rows.isEmpty() && rows.first().isCurrent)
        m_current = rows.takeFirst();
    setRows(rows);
    emit changed();
}

int DeviceList::rowOf(const QString &id, int from) const {
    const auto row = std::find_if(m_rows.begin() + from, m_rows.end(),
                                  [&id](const auto &each) { return each.id == id; });
    return row == m_rows.end() ? -1 : int(row - m_rows.begin());
}

// Rows that stay are not made again, so the focus stays too.
void DeviceList::setRows(const QList<account::DeviceRow> &rows) {
    for (int i = int(m_rows.size()) - 1; i >= 0; --i) {
        if (std::ranges::find(rows, m_rows.at(i).id, &account::DeviceRow::id) != rows.end())
            continue;
        beginRemoveRows({}, i, i);
        m_rows.removeAt(i);
        endRemoveRows();
    }
    for (int i = 0; i < rows.size(); ++i) {
        const int before = rowOf(rows.at(i).id, i);
        if (before < 0) {
            beginInsertRows({}, i, i);
            m_rows.insert(i, rows.at(i));
            endInsertRows();
        } else if (before > i) {
            beginMoveRows({}, before, before, {}, i);
            m_rows.move(before, i);
            endMoveRows();
        }
    }
    m_rows = rows;
    if (!m_rows.isEmpty())
        emit dataChanged(index(0), index(int(m_rows.size()) - 1));
}

int DeviceList::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant DeviceList::data(const QModelIndex &index, int role) const {
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const auto &row = m_rows.at(index.row());
    switch (role) {
    case NameRole:
        return row.name;
    case CreatedRole:
        return row.created;
    case RemovingRole:
        return row.isRemoving;
    case RemoveNameRole:
        return row.removeName;
    default:
        return {};
    }
}

QHash<int, QByteArray> DeviceList::roleNames() const {
    return {{NameRole, "name"_ba},
            {CreatedRole, "created"_ba},
            {RemovingRole, "removing"_ba},
            {RemoveNameRole, "removeName"_ba}};
}

void DeviceList::askToRemove(int row) {
    m_askedId = m_rows.at(row).id;
    m_question = account::removeQuestion(m_rows.at(row).name, m_session.catalog);
    m_asks = true;
    emit changed();
}

void DeviceList::keep() {
    m_asks = false;
    emit changed();
}

void DeviceList::remove() {
    m_asks = false;
    const QString id = m_askedId;
    m_removing.insert(id);
    update();
    m_session.account.removeDevice(id).then(this, [this, id](bool isGone) {
        m_removing.remove(id);
        m_hasFailed = m_hasFailed || !isGone;
        update();
    });
}

void DeviceList::closeFailure() {
    m_hasFailed = false;
    emit changed();
}

} // namespace krtek::app
