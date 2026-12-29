// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/rules-page.h"
#include "private-networks/tunnel-page.h"
#include "row-list.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The fields of a rule, in its own editor and as a step of repairing split DNS.
class RuleForm : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::networks::RulePage state READ state NOTIFY changed)
    Q_PROPERTY(krtek::FieldRows *ranges READ ranges CONSTANT)
    // Rows of {key, text}, which can be none.
    Q_PROPERTY(QAbstractItemModel *wifiNames READ wifiNames CONSTANT)

public:
    // Without `original` for a new rule.
    RuleForm(Session &session, const std::optional<networks::LocalRule> &original);

    const networks::RulePage &state() const { return m_state; }
    FieldRows *ranges() { return &m_editor.ranges(); }
    QAbstractItemModel *wifiNames() { return &m_wifiNames; }
    networks::RuleEditor &editor() { return m_editor; }

    Q_INVOKABLE void setName(const QString &name);
    Q_INVOKABLE void setEnabled(bool on);
    Q_INVOKABLE void addWifiName();
    Q_INVOKABLE void typeWifiName(const QString &key, const QString &text);
    Q_INVOKABLE void removeWifiName(const QString &key);
    // "Use connected Wi-Fi". The page has to show `state.wifiText` after it.
    Q_INVOKABLE void useConnectedWifi();

signals:
    void changed();

private:
    void update();
    std::optional<networks::ConnectedWifi> connectedWifi() const;

    Session &m_session;
    networks::RuleEditor m_editor;
    networks::RulePage m_state;
    RowsOf<networks::TextRow> m_wifiNames;
};

} // namespace krtek::app
