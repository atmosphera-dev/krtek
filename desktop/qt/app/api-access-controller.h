// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "api-test.h"
#include "row-list.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "API access".
class ApiAccessController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::RowList *methods READ methods CONSTANT)
    // The question before one is deleted.
    Q_PROPERTY(bool asks READ asks NOTIFY changed)
    Q_PROPERTY(QString question READ question NOTIFY changed)
    Q_PROPERTY(bool deletesInUse READ deletesInUse NOTIFY changed)

public:
    explicit ApiAccessController(Session &session);

    RowList *methods() { return &m_methods; }
    bool asks() const { return m_asks; }
    const QString &question() const { return m_question; }
    bool deletesInUse() const { return m_deletesInUse; }

    Q_INVOKABLE void setOn(const QString &id, bool on);
    // Only if it can be reached.
    Q_INVOKABLE void use(const QString &id);
    Q_INVOKABLE void test(const QString &id);
    Q_INVOKABLE void add();
    Q_INVOKABLE void edit(const QString &id);
    Q_INVOKABLE void askToDelete(const QString &id);
    Q_INVOKABLE void keep();
    Q_INVOKABLE void confirmDeletion();

signals:
    void changed();

private:
    ApiTest &testOf(const QString &id);
    void lookWhetherItIsInUse();
    void update();

    Session &m_session;
    RowsOf<settings::AccessMethodRow> m_methods;
    QHash<QString, ApiTest *> m_tests;
    // These stay while the dialog fades away.
    QString m_askedId;
    QString m_question;
    bool m_deletesInUse = false;
    bool m_asks = false;
};

} // namespace krtek::app
