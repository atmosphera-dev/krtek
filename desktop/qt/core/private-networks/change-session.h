// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/policy-access.h"

namespace krtek::networks {

// The changes that one page makes, one at a time, and what went wrong with the last one.
class ChangeSession : public QObject {
    Q_OBJECT

public:
    // With Kept the page has entries to lose: it also stays when the service stays away, until the user
    // closes it.
    enum class Entries { None, Kept };

    explicit ChangeSession(PolicyAccess &access, Entries entries = Entries::None,
                           QObject *parent = nullptr);

    bool isSaving() const { return m_isSaving; }
    const MaybeProblem &problem() const { return m_problem; }
    void clearProblem();

    // False if there is nothing to change, or while another change is being saved. After a conflict,
    // `finished` gets the settings that it was found in. The next change starts from those, so that it
    // can replace what the user was told about.
    bool save(const PrepareChange &prepare, const PolicyAccess::Finished &finished = {});
    bool deleteTunnel(const PrepareChange &prepare, const PolicyAccess::Finished &finished = {});

signals:
    void changed();

private:
    using Send = void (PolicyAccess::*)(const Policy &, PrepareChange, PolicyAccess::Finished);
    bool start(Send send, const PrepareChange &prepare, const PolicyAccess::Finished &finished);
    void finish(const PolicyChange &change);

    PolicyAccess &m_access;
    const Entries m_entries;
    bool m_isSaving = false;
    MaybeProblem m_problem;
    // What the last conflict was with, and the settings that were shown then. It only counts while those
    // are still shown.
    std::optional<Policy> m_conflict;
    quint64 m_shownThen = 0;
    std::shared_ptr<void> m_keptPage;
};

} // namespace krtek::networks
