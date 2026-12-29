// SPDX-License-Identifier: GPL-3.0-or-later
// One change of the settings of the private networks, which others can change at the same time.
#pragma once

#include "private-networks/types.h"
#include "result.h"

#include <functional>

namespace krtek::networks {

// What saving would do, decided against the settings that are stored now.
struct PreparedChange {
    enum class Kind {
        Change,
        // The settings are as the user wanted already.
        Unchanged,
        // Somebody has changed the same thing.
        Conflict,
        // The change can't be made in these settings.
        Refused,
    };

    Kind kind = Kind::Unchanged;
    Policy policy{};                                   // with Change
    EditorProblem problem = EditorProblem::SaveFailed; // with Refused

    bool operator==(const PreparedChange &) const = default;
};

using PrepareChange = std::function<PreparedChange(const Policy &)>;

// The settings after a change that was not saved. None if the service stayed away.
struct NewestPolicy {
    std::optional<Policy> policy{};
    // Stored by something newer, so this version can't read them.
    bool unreadable = false;
    // The change was sent over a connection that is gone.
    bool reconnected = false;
};

// Decides what to do next, and leaves the asking to its owner: save what `next()` has, tell the
// result to `saved()`, read again when `next()` says so, and tell the settings to `read()`.
//
// A change is made again in newer settings when they have moved on, up to three times, and once when
// the service went away before it answered. That it was saved without an answer shows in the settings:
// then `prepare` finds nothing to change. What the service refuses for another reason is never
// repeated.
class PolicyChange {
public:
    enum class Step { Save, Read, Success, Conflict, Refused, Error };

    PolicyChange(const Policy &shown, PrepareChange prepare);

    Step next() const { return m_next; }
    // With Save what to save. With Conflict and Refused the settings that it was found in.
    const Policy &policy() const { return m_policy; }
    // With Error. Never Conflict.
    PolicyError error() const { return m_error; }
    // With Error: the service can't be reached at all.
    bool isServiceAway() const { return m_isServiceAway; }
    // What to tell the user. Nothing with Success, and while it goes on.
    MaybeProblem problem() const;

    void saved(const Result<Done, PolicyError> &result);
    void read(const NewestPolicy &newest);

private:
    void prepareIn(const Policy &policy);
    void fail(PolicyError error, bool isServiceAway = false);

    PrepareChange m_prepare;
    Step m_next = Step::Error;
    Policy m_policy;
    PolicyError m_error = PolicyError::Failed;
    EditorProblem m_refusal = EditorProblem::SaveFailed;
    bool m_isServiceAway = false;
    int m_conflicts = 0;
    bool m_wasLost = false;
};

} // namespace krtek::networks
