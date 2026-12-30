// SPDX-License-Identifier: GPL-3.0-or-later
// The open editors of the private networks. Each compares with what it was opened with, or with what the
// last conflict was about, and keeps what the user has typed whatever changes meanwhile. `saved()` tells
// that everything is stored and the page can close.
#pragma once

#include "field-rows.h"
#include "private-networks/change-session.h"
#include "private-networks/prepared-change.h"
#include "private-networks/rule-texts.h"

#include <QTimer>

#include <chrono>

namespace krtek::networks {

class Editor : public QObject {
    Q_OBJECT

public:
    explicit Editor(PolicyAccess &access, QObject *parent = nullptr);

    bool isSaving() const { return m_changes.isSaving(); }
    const MaybeProblem &problem() const { return m_changes.problem(); }
    bool isDirty() const { return !m_isSaved && hasChanges(); }
    void save();

signals:
    void changed();
    void saved();

protected:
    virtual bool hasChanges() const = 0;
    virtual PrepareChange prepareChange() const = 0;
    // After a conflict the user has seen the message, so a second save may replace what is stored.
    // After saving, this is what the next save starts from.
    virtual void rebase(const Policy &policy) = 0;
    // Call when the user has changed something.
    void edited();

    PolicyAccess &m_access;

private:
    void finishSaving(const Policy &stored);
    void keepEntries();

    ChangeSession m_changes;
    bool m_isSaved = false;
    std::shared_ptr<void> m_keptPage;
};

// "Edit routed ranges"
class RangesEditor : public Editor {
    Q_OBJECT

public:
    RangesEditor(PolicyAccess &access, const Tunnel &tunnel, QObject *parent = nullptr);

    FieldRows &ranges() { return m_ranges; }
    const Tunnel &shown() const { return m_shown; }

private:
    bool hasChanges() const override { return m_ranges.texts() != m_shown.routedRanges; }
    PrepareChange prepareChange() const override;
    void rebase(const Policy &policy) override;

    FieldRows m_ranges;
    Tunnel m_shown;
};

// "Auto-switch WireGuard"
class ConditionsEditor : public Editor {
    Q_OBJECT

public:
    ConditionsEditor(PolicyAccess &access, const Tunnel &tunnel, QObject *parent = nullptr);

    const ConditionsDraft &draft() const { return m_draft; }
    const Tunnel &shown() const { return m_shown; }
    void setDraft(const ConditionsDraft &draft);

private:
    bool hasChanges() const override;
    PrepareChange prepareChange() const override;
    void rebase(const Policy &policy) override;

    ConditionsDraft m_draft;
    Tunnel m_shown;
};

// "Add rule" without a rule, "Edit rule" with the one that was clicked.
class RuleEditor : public Editor {
    Q_OBJECT

public:
    // Long enough for a slow answer before saying that the name of the Wi-Fi can be typed in.
    RuleEditor(PolicyAccess &access, const std::optional<LocalRule> &original,
               std::chrono::milliseconds patience = std::chrono::seconds(5),
               QObject *parent = nullptr);

    RuleDraft draft() const;
    FieldRows &ranges() { return m_ranges; }
    void setName(const QString &name);
    void setEnabled(bool on);
    void typeWifiName(quint64 id, const QString &text);
    void addWifiName();
    void removeWifiName(quint64 id);
    bool canAddWifiName() const { return m_draft.wifiNames.size() < maxWifiNamesPerRule; }

    // "Use connected Wi-Fi". Without a name yet, it waits for `onConnectedWifi()`.
    void fillConnectedWifi(const std::optional<ConnectedWifi> &wifi);
    void onConnectedWifi(const std::optional<ConnectedWifi> &wifi);
    const std::optional<WifiRequestProblem> &wifiProblem() const { return m_wifiProblem; }

private:
    bool hasChanges() const override { return !sameRuleDraft(draft(), m_baseline); }
    PrepareChange prepareChange() const override;
    void rebase(const Policy &policy) override;
    void setWifiNames(const QList<WifiRow> &rows);
    void fill(const WifiName &name);
    void stopWaiting(const std::optional<WifiRequestProblem> &problem = {});

    RuleDraft m_draft; // without the ranges
    FieldRows m_ranges;
    RuleDraft m_baseline;
    std::optional<LocalRule> m_original;
    bool m_isWaiting = false;
    QTimer m_patience;
    std::optional<WifiRequestProblem> m_wifiProblem;
};

// "Edit Split DNS", its first setup, and its repair together with a new rule.
class SplitDnsEditor : public Editor {
    Q_OBJECT

public:
    SplitDnsEditor(PolicyAccess &access, const Policy &opened, const SplitDnsEdit &edit,
                   QObject *parent = nullptr);

    const SplitDnsEdit &edit() const { return m_edit; }
    void setDraft(const SplitDnsDraft &draft);
    // The settings to choose rules and the tunnel from, with the new rule if there is one.
    Policy choices() const;
    bool canSave() const;

private:
    bool hasChanges() const override { return isChanged(m_edit); }
    PrepareChange prepareChange() const override;
    void rebase(const Policy &policy) override;
    Policy current() const { return m_access.policy().value_or(m_opened); }

    const Policy m_opened;
    SplitDnsEdit m_edit;
};

} // namespace krtek::networks
