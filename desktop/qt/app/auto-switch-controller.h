// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "editor-controller.h"
#include "private-networks/tunnel-page.h"
#include "row-list.h"

namespace krtek::app {

// "Auto-switch WireGuard"
class AutoSwitchController : public EditorController {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::networks::ConditionsPage state READ state NOTIFY changed)
    // Rows of networks::GroupRow
    Q_PROPERTY(QAbstractItemModel *groups READ groups CONSTANT)

public:
    explicit AutoSwitchController(Session &session);

    const networks::ConditionsPage &state() const { return m_state; }
    QAbstractItemModel *groups() { return &m_groups; }

    Q_INVOKABLE void setEnabled(bool on);
    Q_INVOKABLE void chooseMode(krtek::networks::ConditionMode mode);
    Q_INVOKABLE void addGroup();
    Q_INVOKABLE void addCurrentWifi();
    Q_INVOKABLE void addCurrentSubnet();
    Q_INVOKABLE void chooseNetwork(const QString &key, krtek::networks::GroupNetwork network);
    Q_INVOKABLE void typeWifiName(const QString &key, const QString &text);
    Q_INVOKABLE void typeRange(const QString &key, const QString &text);
    Q_INVOKABLE void removeGroup(const QString &key);
    Q_INVOKABLE void save() override;

signals:
    void changed();
    // The user goes on with this one.
    void groupAdded(int position);

private:
    void update();
    std::optional<networks::CurrentNetwork> network() const;
    void
    edit(const std::function<networks::ConditionsDraft(const networks::ConditionsDraft &)> &change);
    void
    add(const std::function<networks::ConditionsDraft(const networks::ConditionsDraft &)> &change);
    void add(const std::optional<networks::ConditionGroup> &group);

    std::unique_ptr<networks::ConditionsEditor> m_editor;
    networks::ConditionsPage m_state;
    RowsOf<networks::GroupRow> m_groups;
};

} // namespace krtek::app
