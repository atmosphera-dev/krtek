// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home/active-features.h"
#include "session.h"

#include <QAbstractListModel>
#include <qqmlregistration.h>

namespace krtek::app {

// The rows of the page. They live as long as the page is open.
class ActiveFeaturesController : public QAbstractListModel {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool isEmpty READ isEmpty NOTIFY isEmptyChanged)

public:
    enum Role { NameRole = Qt::UserRole, ActiveRole };

    explicit ActiveFeaturesController(Session &session);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    bool isEmpty() const { return m_rows.isEmpty(); }

    // Opens the setting behind a feature, and shows it there.
    Q_INVOKABLE void open(int row);

signals:
    void isEmptyChanged();

private:
    void update();
    void refresh();

    Session &m_session;
    QList<home::FeatureRow> m_rows;
};

} // namespace krtek::app
