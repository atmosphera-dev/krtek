// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/policy-access.h"

namespace krtek::networks {

// Settings that others can change too. They are compared as a whole like in the service, and the page
// sees a change of its own only after `show()`.
class FakePolicyAccess : public PolicyAccess {
public:
    explicit FakePolicyAccess(const std::optional<Policy> &policy) : m_shown(policy) {
        if (policy)
            stored = *policy;
    }

    Policy stored;
    // Instead of saving, one for each time.
    QList<PolicyError> refusals;
    bool isAway = false;
    // Changes wait until `letGo()`.
    bool holds = false;

    int saves = 0;
    int keptPages = 0;
    QList<quint64> deletedFrom; // the snapshots

    bool isRead() const override { return true; }
    const std::optional<Policy> &policy() const override { return m_shown; }

    void save(const Policy &shown, PrepareChange prepare, Finished finished) override {
        run({shown, prepare, finished, false});
    }
    void deleteTunnel(const Policy &shown, PrepareChange prepare, Finished finished) override {
        run({shown, prepare, finished, true});
    }
    std::shared_ptr<void> keepPage() override {
        ++keptPages;
        return {this, [this](void *) { --keptPages; }};
    }

    void letGo() {
        holds = false;
        for (const auto &request : std::exchange(m_waiting, {}))
            run(request);
    }

    // A change from somewhere else.
    void meddle(const std::function<void(Policy &)> &edit) {
        edit(stored);
        ++stored.snapshot;
    }
    void show() {
        m_shown = stored;
        emit policyChanged();
    }

private:
    struct Request {
        Policy shown;
        PrepareChange prepare;
        Finished finished;
        bool isDeletion;
    };

    void run(const Request &request) {
        using Step = PolicyChange::Step;
        if (holds) {
            m_waiting << request;
            return;
        }
        PolicyChange change(request.shown, request.prepare);
        while (change.next() == Step::Save || change.next() == Step::Read) {
            if (change.next() == Step::Save)
                change.saved(store(change.policy(), request.isDeletion));
            else
                change.read(isAway ? NewestPolicy() : NewestPolicy{.policy = stored});
        }
        request.finished(change);
    }

    Result<Done, PolicyError> store(const Policy &policy, bool isDeletion) {
        ++saves;
        if (isDeletion)
            deletedFrom << policy.snapshot;
        if (!refusals.isEmpty())
            return refusals.takeFirst();
        if (policy.snapshot != stored.snapshot)
            return PolicyError::Conflict;
        const auto snapshot = stored.snapshot;
        stored = policy;
        if (isDeletion)
            stored.tunnels.clear();
        stored.snapshot = snapshot + 1;
        return Done();
    }

    std::optional<Policy> m_shown;
    QList<Request> m_waiting;
};

} // namespace krtek::networks
