// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/policy-access.h"

namespace krtek::networks {

PolicyError policyError(DeleteTunnelError error) {
    switch (error) {
    case DeleteTunnelError::Conflict:
        return PolicyError::Conflict;
    case DeleteTunnelError::InUseBySplitDns:
        return PolicyError::Invalid;
    case DeleteTunnelError::Unsupported:
        return PolicyError::Unsupported;
    case DeleteTunnelError::Failed:
        return PolicyError::Failed;
    }
    Q_UNREACHABLE_RETURN(PolicyError::Failed);
}

DeleteTunnelError deletionError(EditorProblem problem) {
    switch (problem) {
    case EditorProblem::Conflict:
        return DeleteTunnelError::Conflict;
    case EditorProblem::InvalidRule:
        return DeleteTunnelError::InUseBySplitDns;
    case EditorProblem::Unsupported:
        return DeleteTunnelError::Unsupported;
    default:
        return DeleteTunnelError::Failed;
    }
}

} // namespace krtek::networks
