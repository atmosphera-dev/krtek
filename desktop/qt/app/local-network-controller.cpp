// SPDX-License-Identifier: GPL-3.0-or-later
#include "local-network-controller.h"

#include "private-networks/editor-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

using networks::Policy;

LocalNetworkController::LocalNetworkController(Session &session)
    : m_session(session), m_changes(session.policySaver) {
    using Service = service::ServiceState;
    connect(&session.policySaver, &PolicySaver::policyChanged, this,
            &LocalNetworkController::update);
    connect(&session.service, &Service::networksChanged, this, &LocalNetworkController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &LocalNetworkController::update);
    connect(&m_changes, &networks::ChangeSession::changed, this, &LocalNetworkController::update);
    connect(&m_deletion, &networks::DeletionQuestion::changed, this,
            &LocalNetworkController::update);
    connect(&m_deletion, &networks::DeletionQuestion::deleted, this,
            &LocalNetworkController::ruleDeleted);
    update();
}

void LocalNetworkController::update() {
    const auto &policy = m_session.policySaver.policy();
    const auto &status = m_session.service.networks().local;
    const Catalog &catalog = m_session.catalog;
    m_state =
        networks::rulesPage({.condition = m_session.policySaver.condition(),
                             .policy = policy,
                             .status = status,
                             .problem = m_deletion.isOpen() ? std::nullopt : m_changes.problem()},
                            catalog);
    const auto rows =
        policy ? networks::ruleRows(*policy, status, catalog) : QList<networks::RuleRow>();
    QStringList keys;
    for (const auto &row : rows)
        keys << row.key;
    m_deletion.setExisting(keys);
    m_rules.setRows(rows);
    emit changed();
}

void LocalNetworkController::setAllowsLan(bool on) {
    m_session.client.setAllowLan(on);
}

void LocalNetworkController::switchRules(bool on) {
    if (on) {
        m_asksToEnable = true;
        m_changes.clearProblem();
        emit changed();
    } else {
        m_changes.save(
            [](const Policy &policy) { return networks::prepareRulesSwitch(policy, false); });
    }
}

void LocalNetworkController::enableRules() {
    if (!m_asksToEnable)
        return;
    cancelEnabling();
    m_changes.save([](const Policy &policy) { return networks::prepareRulesSwitch(policy, true); });
}

void LocalNetworkController::cancelEnabling() {
    m_asksToEnable = false;
    emit changed();
}

void LocalNetworkController::setExcludedAppsSkip(bool on) {
    m_changes.save(
        [on](const Policy &policy) { return networks::prepareExcludedAppsSwitch(policy, on); });
}

void LocalNetworkController::addRule() {
    m_session.navigation.push(Route::LocalNetworkRule);
}

void LocalNetworkController::editRule(const QString &key) {
    const auto &policy = m_session.policySaver.policy();
    if (const auto rule = policy ? networks::ruleWithKey(policy->rules, key) : std::nullopt)
        m_session.navigation.push(Route::LocalNetworkRule, {{u"id"_s, rule->id}});
}

void LocalNetworkController::askToDelete(const QString &key) {
    const auto &policy = m_session.policySaver.policy();
    const auto rule = policy ? networks::ruleWithKey(policy->rules, key) : std::nullopt;
    if (!rule || m_deletion.isDeleted(key))
        return;
    m_changes.clearProblem();
    // As the rule was shown, whatever it is called later.
    m_deletionText = networks::deleteRuleText(*rule, m_session.catalog);
    m_ruleToDelete = *rule;
    m_hadTwin = networks::hasTwin(policy->rules, rule->id);
    m_deletion.ask(key);
}

void LocalNetworkController::cancelDeletion() {
    m_changes.clearProblem();
    m_deletion.cancel();
}

void LocalNetworkController::confirmDeletion() {
    if (m_changes.isSaving() || !m_deletion.confirm())
        return;
    const bool isStarted = m_changes.save(
        [rule = m_ruleToDelete, hadTwin = m_hadTwin](const Policy &policy) {
            return networks::prepareRuleDeletion(policy, rule, hadTwin);
        },
        [this](const networks::PolicyChange &change) { m_deletion.finish(!change.problem()); });
    if (!isStarted)
        m_deletion.finish(false);
}

QString LocalNetworkController::deletionError() const {
    return m_deletion.hasFailed() ? networks::problemText(m_changes.problem(), m_session.catalog)
                                  : QString();
}

} // namespace krtek::app
