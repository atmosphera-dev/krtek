// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/device-rows.h"
#include "session.h"

#include <QAbstractListModel>
#include <qqmlregistration.h>

namespace krtek::app {

// The devices of the account, and removing them. The one in use is not among the rows, because it can't
// be removed here.
class DeviceList : public QAbstractListModel {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool isEmpty READ isEmpty NOTIFY changed)
    Q_PROPERTY(QString currentName READ currentName NOTIFY changed)
    Q_PROPERTY(QString currentCreated READ currentCreated NOTIFY changed)
    // The question before a device is removed, and whether that has failed.
    Q_PROPERTY(bool asks READ asks NOTIFY changed)
    Q_PROPERTY(QString question READ question NOTIFY changed)
    Q_PROPERTY(bool hasFailed READ hasFailed NOTIFY changed)

public:
    enum Role { NameRole = Qt::UserRole, CreatedRole, RemovingRole, RemoveNameRole };

    explicit DeviceList(Session &session, QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    bool isEmpty() const { return m_rows.isEmpty() && m_current.id.isEmpty(); }
    // Empty if it is not in the list.
    QString currentName() const { return m_current.name; }
    QString currentCreated() const { return m_current.created; }
    bool asks() const { return m_asks; }
    QString question() const { return m_question; }
    bool hasFailed() const { return m_hasFailed; }

    Q_INVOKABLE void askToRemove(int row);
    Q_INVOKABLE void keep();
    Q_INVOKABLE void remove();
    Q_INVOKABLE void closeFailure();

signals:
    void changed();

private:
    void update();
    void setRows(const QList<account::DeviceRow> &rows);
    int rowOf(const QString &id, int from) const;

    Session &m_session;
    QList<account::DeviceRow> m_rows;
    account::DeviceRow m_current;
    QSet<QString> m_removing;
    // Both stay while the dialog fades away.
    QString m_askedId;
    QString m_question;
    bool m_asks = false;
    bool m_hasFailed = false;
};

} // namespace krtek::app
