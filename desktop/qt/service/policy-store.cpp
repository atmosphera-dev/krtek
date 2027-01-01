// SPDX-License-Identifier: GPL-3.0-or-later
#include "policy-store.h"

#include "network-conversions.h"

namespace krtek::service {

quint64 PolicyStore::remember(const rpc::Settings &settings) {
    const auto policy = valueOf(settings, &rpc::Settings::hasLocalNetworkAccess,
                                &rpc::Settings::localNetworkAccess);
    if (m_snapshot == 0 || policy != m_policy) {
        ++m_snapshot;
        m_policy = policy;
    }
    return m_snapshot;
}

std::optional<rpc::LocalNetworkAccess> PolicyStore::expected(quint64 snapshot) const {
    return snapshot != 0 && snapshot == m_snapshot ? std::optional(m_policy) : std::nullopt;
}

Result<rpc::LocalNetworkPolicyUpdate, networks::PolicyError>
PolicyStore::update(const networks::Policy &policy) const {
    const auto stored = expected(policy.snapshot);
    if (!stored)
        return networks::PolicyError::Conflict;
    const auto changed = writePolicy(*stored, policy);
    if (!changed)
        return changed.error();
    rpc::LocalNetworkPolicyUpdate update;
    update.setPolicy(changed.value());
    update.setExpected(*stored);
    return update;
}

} // namespace krtek::service
