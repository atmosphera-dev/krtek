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
    // Rows of {key, text}. Names can look the same, so they are removed by their key.
    Q_PROPERTY(QAbstractItemModel *wifiNames READ wifiNames CONSTANT)
    Q_PROPERTY(QAbstractItemModel *addressRanges READ addressRanges CONSTANT)

public:
    explicit AutoSwitchController(Session &session);

    const networks::ConditionsPage &state() const { return m_state; }
    QAbstractItemModel *wifiNames() { return &m_wifiNames; }
    QAbstractItemModel *addressRanges() { return &m_ranges; }

    Q_INVOKABLE void setEnabled(bool on);
    Q_INVOKABLE void chooseMode(krtek::networks::ConditionMode mode);
    Q_INVOKABLE void typeWifiName(const QString &text);
    Q_INVOKABLE void addWifiName(); // what was typed
    Q_INVOKABLE void addCurrentWifi();
    Q_INVOKABLE void removeWifiName(const QString &key);
    Q_INVOKABLE void typeRange(const QString &text);
    Q_INVOKABLE void addRange();
    Q_INVOKABLE void addCurrentSubnet();
    Q_INVOKABLE void removeRange(const QString &key);
    Q_INVOKABLE void save() override;

signals:
    void changed();

private:
    void update();
    std::optional<networks::CurrentNetwork> network() const;
    void
    edit(const std::function<networks::ConditionsDraft(const networks::ConditionsDraft &)> &change);

    std::unique_ptr<networks::ConditionsEditor> m_editor;
    networks::ConditionsPage m_state;
    RowsOf<networks::TextRow> m_wifiNames;
    RowsOf<networks::TextRow> m_ranges;
};

} // namespace krtek::app
