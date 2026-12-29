// SPDX-License-Identifier: GPL-3.0-or-later
#include "rule-form.h"

namespace krtek::app {

RuleForm::RuleForm(Session &session, const std::optional<networks::LocalRule> &original)
    : m_session(session), m_editor(session.policySaver, original) {
    connect(&m_editor, &networks::Editor::changed, this, &RuleForm::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &RuleForm::update);
    connect(&session.service, &service::ServiceState::networksChanged, this,
            [this] { m_editor.onConnectedWifi(connectedWifi()); });
    update();
}

std::optional<networks::ConnectedWifi> RuleForm::connectedWifi() const {
    const auto &status = m_session.service.networks().local;
    return status ? std::optional(status->connectedWifi) : std::nullopt;
}

void RuleForm::update() {
    const Catalog &catalog = m_session.catalog;
    m_state = networks::rulePage(m_editor, catalog);
    m_editor.ranges().setDescribe(
        [&catalog](const QString &text) { return networks::describeRuleRange(text, catalog); });
    QList<networks::TextRow> rows;
    for (const auto &row : m_editor.draft().wifiNames)
        rows << networks::TextRow{.key = QString::number(row.id), .text = row.text};
    m_wifiNames.setRows(rows);
    emit changed();
}

void RuleForm::setName(const QString &name) {
    m_editor.setName(name);
}

void RuleForm::setEnabled(bool on) {
    m_editor.setEnabled(on);
}

void RuleForm::addWifiName() {
    m_editor.addWifiName();
}

void RuleForm::typeWifiName(const QString &key, const QString &text) {
    m_editor.typeWifiName(key.toULongLong(), text);
}

void RuleForm::removeWifiName(const QString &key) {
    m_editor.removeWifiName(key.toULongLong());
}

void RuleForm::useConnectedWifi() {
    m_editor.fillConnectedWifi(connectedWifi());
}

} // namespace krtek::app
