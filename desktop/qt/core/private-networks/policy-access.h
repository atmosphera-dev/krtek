// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/policy-change.h"
#include "private-networks/policy-rules.h"

#include <QObject>

#include <memory>

namespace krtek::networks {

// The stored settings, and the one way to change them. Changes are saved one after the other.
class PolicyAccess : public QObject {
    Q_OBJECT

public:
    using Finished = std::function<void(const PolicyChange &)>;
    using QObject::QObject;

    // False until the service was asked for the first time.
    virtual bool isRead() const = 0;
    // Nothing while they can't be read or understood.
    virtual const std::optional<Policy> &policy() const = 0;
    PolicyCondition condition() const { return policyCondition(isRead(), policy()); }

    // `shown` are the settings that the user has changed.
    virtual void save(const Policy &shown, PrepareChange prepare, Finished finished) = 0;
    // Deletes the tunnel, with its keys, instead of saving. `Invalid` is the refusal because split DNS
    // would be left without it, see `deletionError()`.
    virtual void deleteTunnel(const Policy &shown, PrepareChange prepare, Finished finished) = 0;

    // Keeps the page open while the service is away, for as long as somebody has the result.
    [[nodiscard]] virtual std::shared_ptr<void> keepPage() = 0;

signals:
    void policyChanged();
};

PolicyError policyError(DeleteTunnelError error);
// Why a tunnel was not deleted.
DeleteTunnelError deletionError(EditorProblem problem);

} // namespace krtek::networks
