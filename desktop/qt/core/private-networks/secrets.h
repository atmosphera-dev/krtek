// SPDX-License-Identifier: GPL-3.0-or-later
// What holds the keys of an import on its way to the service. It is overwritten as soon as nobody
// needs it any more, and can't be shown, logged or copied by accident: only a handle is copied.
#pragma once

#include "private-networks/types.h"

#include <QByteArray>

#include <memory>

namespace krtek::networks {

// Overwrites the memory in place, also for others that share it. Never for a text of the program.
void wipe(QByteArray &bytes);
void wipe(QString &text);

class SecretBytes {
public:
    // Takes a copy of its own.
    explicit SecretBytes(QByteArrayView bytes);

    const QByteArray &bytes() const { return *m_bytes; }

private:
    std::shared_ptr<const QByteArray> m_bytes;
};

class SecretTunnel {
public:
    // Takes a copy of its own.
    explicit SecretTunnel(const ManualTunnel &typed);

    const ManualTunnel &tunnel() const { return *m_tunnel; }

private:
    std::shared_ptr<const ManualTunnel> m_tunnel;
};

} // namespace krtek::networks
