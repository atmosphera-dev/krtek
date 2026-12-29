// SPDX-License-Identifier: GPL-3.0-or-later
#include "row-list.h"

namespace krtek {

QVariant RowList::data(const QModelIndex &index, int role) const {
    const int property = role - Qt::UserRole;
    if (!checkIndex(index, CheckIndexOption::IndexIsValid) || property < 0 ||
        property >= m_type.propertyCount())
        return {};
    return m_type.property(property).readOnGadget(rowAt(index.row()));
}

QHash<int, QByteArray> RowList::roleNames() const {
    QHash<int, QByteArray> names;
    for (int i = 0; i < m_type.propertyCount(); ++i)
        names[Qt::UserRole + i] = m_type.property(i).name();
    return names;
}

} // namespace krtek
