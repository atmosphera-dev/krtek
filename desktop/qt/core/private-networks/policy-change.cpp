// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/policy-change.h"

#include <utility>

namespace krtek::networks {

PolicyChange::PolicyChange(const Policy &shown, PrepareChange prepare)
    : m_prepare(std::move(prepare)) {
    prepareIn(shown);
}

void PolicyChange::prepareIn(const Policy &policy) {
    const auto prepared = m_prepare(policy);
    m_policy = policy;
    switch (prepared.kind) {
    case PreparedChange::Kind::Change:
        m_policy = prepared.policy;
        m_next = Step::Save;
        break;
    case PreparedChange::Kind::Unchanged:
        m_next = Step::Success;
        break;
    case PreparedChange::Kind::Conflict:
        m_next = Step::Conflict;
        break;
    case PreparedChange::Kind::Refused:
        m_next = Step::Refused;
        m_refusal = prepared.problem;
        break;
    }
}

void PolicyChange::saved(const Result<Done, PolicyError> &result) {
    if (result) {
        m_next = Step::Success;
        return;
    }
    m_error = result.error();
    // "Failed" can also mean that the answer was lost, and only the settings tell.
    if (m_error == PolicyError::Conflict || m_error == PolicyError::Failed)
        m_next = Step::Read;
    else
        fail(m_error);
}

void PolicyChange::read(const NewestPolicy &newest) {
    if (!newest.policy)
        return fail(PolicyError::Failed, !newest.unreadable);
    constexpr int mostRepeats = 3;
    bool canRepeat = false;
    if (m_error == PolicyError::Conflict)
        canRepeat = ++m_conflicts <= mostRepeats;
    else
        canRepeat = newest.reconnected && !std::exchange(m_wasLost, true);
    prepareIn(*newest.policy);
    if (m_next == Step::Save && !canRepeat)
        fail(PolicyError::Failed);
}

MaybeProblem PolicyChange::problem() const {
    switch (m_next) {
    case Step::Save:
    case Step::Read:
    case Step::Success:
        return {};
    case Step::Conflict:
        return EditorProblem::Conflict;
    case Step::Refused:
        return m_refusal;
    case Step::Error:
        break;
    }
    switch (m_error) {
    case PolicyError::Conflict:
        return EditorProblem::Conflict;
    case PolicyError::Invalid:
        return EditorProblem::InvalidRule;
    case PolicyError::Unsupported:
        return EditorProblem::Unsupported;
    case PolicyError::Failed:
        return m_isServiceAway ? EditorProblem::ServiceAway : EditorProblem::SaveFailed;
    case PolicyError::DiskFull:
        return EditorProblem::DiskFull;
    case PolicyError::DiskNotWritable:
        return EditorProblem::DiskNotWritable;
    case PolicyError::RangeUsedTwice:
        return EditorProblem::RangeUsedTwice;
    }
    Q_UNREACHABLE_RETURN(EditorProblem::SaveFailed);
}

void PolicyChange::fail(PolicyError error, bool isServiceAway) {
    m_next = Step::Error;
    m_error = error;
    m_isServiceAway = isServiceAway;
}

} // namespace krtek::networks
