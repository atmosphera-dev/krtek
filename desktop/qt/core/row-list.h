// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QAbstractListModel>
#include <QMetaProperty>

#include <algorithm>

namespace krtek {

// The rows of a list on the screen. Each is a Q_GADGET, and its properties are the roles, so that a
// delegate declares them as required properties. `key` tells which row is which: a row that is still
// there keeps its item with focus and scroll position, whatever has changed in it or around it.
class RowList : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY countChanged)

public:
    int count() const { return rowCount(); }
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

signals:
    void countChanged();

protected:
    RowList(const QMetaObject &type, QObject *parent) : QAbstractListModel(parent), m_type(type) {}
    virtual const void *rowAt(int position) const = 0;

private:
    const QMetaObject &m_type;
};

// `Row` has a member `QString key`, which no two rows share.
template <typename Row> class RowsOf : public RowList {
public:
    explicit RowsOf(QObject *parent = nullptr) : RowList(Row::staticMetaObject, parent) {}

    const QList<Row> &rows() const { return m_rows; }
    int rowCount(const QModelIndex &parent = {}) const override {
        return parent.isValid() ? 0 : int(m_rows.size());
    }

    void setRows(const QList<Row> &rows) {
        const auto before = m_rows.size();
        // Only between those that are the same at both ends, as most of a long list are.
        qsizetype start = 0;
        while (start < std::min(before, rows.size()) && m_rows[start].key == rows[start].key)
            ++start;
        qsizetype end = before;
        while (end > start && end - before + rows.size() > start &&
               m_rows[end - 1].key == rows[end - 1 - before + rows.size()].key)
            --end;
        for (qsizetype i = end - 1; i >= start; --i) {
            if (find(rows, m_rows[i].key, start) < 0)
                removeAt(int(i));
        }
        for (qsizetype i = 0; i < rows.size(); ++i)
            put(rows[i], int(i));
        if (m_rows.size() != before)
            emit countChanged();
    }

protected:
    const void *rowAt(int position) const override { return &m_rows.at(position); }

private:
    static qsizetype find(const QList<Row> &rows, const QString &key, qsizetype from) {
        for (qsizetype i = from; i < rows.size(); ++i) {
            if (rows[i].key == key)
                return i;
        }
        return -1;
    }

    void removeAt(int position) {
        beginRemoveRows({}, position, position);
        m_rows.removeAt(position);
        endRemoveRows();
    }

    // Everything before `position` is in its place already.
    void put(const Row &row, int position) {
        const int from = int(find(m_rows, row.key, position));
        if (from < 0) {
            beginInsertRows({}, position, position);
            m_rows.insert(position, row);
            endInsertRows();
            return;
        }
        if (from != position) {
            beginMoveRows({}, from, from, {}, position);
            m_rows.move(from, position);
            endMoveRows();
        }
        if (m_rows[position] != row) {
            m_rows[position] = row;
            emit dataChanged(index(position), index(position));
        }
    }

    QList<Row> m_rows;
};

} // namespace krtek
