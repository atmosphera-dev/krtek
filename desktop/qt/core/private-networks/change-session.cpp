// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/change-session.h"

#include <QPointer>

#include <utility>

namespace krtek::networks {

ChangeSession::ChangeSession(PolicyAccess &access, Entries entries, QObject *parent)
    : QObject(parent), m_access(access), m_entries(entries) {}

void ChangeSession::clearProblem() {
    if (std::exchange(m_problem, {}))
        emit changed();
}

bool ChangeSession::save(const PrepareChange &prepare, const PolicyAccess::Finished &finished) {
    return start(&PolicyAccess::save, prepare, finished);
}

bool ChangeSession::deleteTunnel(const PrepareChange &prepare,
                                 const PolicyAccess::Finished &finished) {
    return start(&PolicyAccess::deleteTunnel, prepare, finished);
}

bool ChangeSession::start(Send send, const PrepareChange &prepare,
                          const PolicyAccess::Finished &finished) {
    const auto shown = m_access.policy();
    if (m_isSaving || !shown)
        return false;
    const auto conflict = std::exchange(m_conflict, {});
    const Policy newest = conflict && m_shownThen == shown->snapshot ? *conflict : *shown;
    m_shownThen = shown->snapshot;
    m_isSaving = true;
    m_problem.reset();
    m_keptPage.reset();
    emit changed();
    (m_access.*send)(newest, prepare,
                     [session = QPointer(this), finished](const PolicyChange &change) {
                         // The page can be gone by now.
                         if (!session)
                             return;
                         session->finish(change);
                         if (finished)
                             finished(change);
                         if (session)
                             emit session->changed();
                     });
    return true;
}

void ChangeSession::finish(const PolicyChange &change) {
    m_isSaving = false;
    m_problem = change.problem();
    if (change.next() == PolicyChange::Step::Conflict)
        m_conflict = change.policy();
    if (m_entries == Entries::Kept && m_problem && change.isServiceAway())
        m_keptPage = m_access.keepPage();
}

} // namespace krtek::networks
