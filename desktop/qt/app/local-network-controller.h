// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/deletion-question.h"
#include "private-networks/rules-page.h"
#include "row-list.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Local network sharing": Mullvad's own sharing, and the rules.
class LocalNetworkController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool allowsLan READ allowsLan NOTIFY changed)
    Q_PROPERTY(krtek::networks::RulesPage state READ state NOTIFY changed)
    // Rows of {key, name, ranges, network, status, canEdit}. The key is what the intents take.
    Q_PROPERTY(QAbstractItemModel *rules READ rules CONSTANT)
    // "Enable local network rules?"
    Q_PROPERTY(bool asksToEnable READ asksToEnable NOTIFY changed)
    // "Delete rule?"
    Q_PROPERTY(bool asksToDelete READ asksToDelete NOTIFY changed)
    Q_PROPERTY(QString deletionText READ deletionText NOTIFY changed)
    Q_PROPERTY(QString deletionError READ deletionError NOTIFY changed)

public:
    explicit LocalNetworkController(Session &session);

    bool allowsLan() const { return m_session.service.settings().allowLan; }
    const networks::RulesPage &state() const { return m_state; }
    QAbstractItemModel *rules() { return &m_rules; }
    bool asksToEnable() const { return m_asksToEnable; }
    bool asksToDelete() const { return m_deletion.isOpen(); }
    const QString &deletionText() const { return m_deletionText; }
    QString deletionError() const;

    Q_INVOKABLE void setAllowsLan(bool on);
    // Asks before the rules go on.
    Q_INVOKABLE void switchRules(bool on);
    Q_INVOKABLE void enableRules();
    Q_INVOKABLE void cancelEnabling();
    Q_INVOKABLE void setExcludedAppsSkip(bool on);
    Q_INVOKABLE void addRule();
    Q_INVOKABLE void editRule(const QString &key);
    Q_INVOKABLE void askToDelete(const QString &key);
    Q_INVOKABLE void cancelDeletion();
    Q_INVOKABLE void confirmDeletion();

signals:
    void changed();
    // The button that had the focus is gone with its rule.
    void ruleDeleted();

private:
    void update();

    Session &m_session;
    networks::ChangeSession m_changes;
    networks::DeletionQuestion m_deletion;
    // As it was shown, and whether another one had its id then.
    networks::LocalRule m_ruleToDelete;
    bool m_hadTwin = false;
    QString m_deletionText;
    networks::RulesPage m_state;
    RowsOf<networks::RuleRow> m_rules;
    bool m_asksToEnable = false;
};

} // namespace krtek::app
