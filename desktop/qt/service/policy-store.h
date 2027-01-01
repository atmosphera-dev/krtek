// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/types.h"
#include "result.h"
#include "rpc-types.h"

namespace krtek::service {

// Holds the exact settings of the private networks that were last read from the service. A change is
// compared with them, and they stay in here: the app gets a copy without keys and a number.
//
// The number goes up only when other settings are read, and is never used again while the app runs.
// A hash of the bytes would not do, because Qt writes unknown fields in another order each time.
class PolicyStore {
public:
    // Gives the number of the settings that these ones hold.
    quint64 remember(const rpc::Settings &settings);

    // The exact stored settings, if they still have this number.
    std::optional<rpc::LocalNetworkAccess> expected(quint64 snapshot) const;

    // The request that compares and sets. A conflict if the settings are other ones by now.
    Result<rpc::LocalNetworkPolicyUpdate, networks::PolicyError>
    update(const networks::Policy &policy) const;

private:
    quint64 m_snapshot = 0; // 0: nothing read yet
    rpc::LocalNetworkAccess m_policy;
};

} // namespace krtek::service
