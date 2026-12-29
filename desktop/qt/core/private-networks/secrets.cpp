// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/secrets.h"

#include <cstring>

namespace krtek::networks {
namespace {

// All texts of the form can be keys, if somebody mixes up the fields.
template <typename Tunnel, typename Use> void forEachText(Tunnel &tunnel, Use use) {
    for (auto *text :
         {&tunnel.privateKey, &tunnel.addresses, &tunnel.dns, &tunnel.mtu, &tunnel.publicKey,
          &tunnel.presharedKey, &tunnel.allowedIps, &tunnel.endpoint, &tunnel.keepalive})
        use(*text);
}

} // namespace

void wipe(QByteArray &bytes) {
    explicit_bzero(const_cast<char *>(bytes.constData()), size_t(bytes.size()));
}

void wipe(QString &text) {
    explicit_bzero(const_cast<QChar *>(text.constData()), size_t(text.size()) * sizeof(QChar));
}

SecretBytes::SecretBytes(QByteArrayView bytes)
    : m_bytes(new QByteArray(bytes.data(), bytes.size()), [](QByteArray *bytes) {
          wipe(*bytes);
          delete bytes;
      }) {}

SecretTunnel::SecretTunnel(const ManualTunnel &typed) {
    auto *tunnel = new ManualTunnel(typed);
    forEachText(*tunnel, [](QString &text) { text = QString(text.constData(), text.size()); });
    m_tunnel.reset(tunnel, [](ManualTunnel *tunnel) {
        forEachText(*tunnel, [](QString &text) { wipe(text); });
        delete tunnel;
    });
}

} // namespace krtek::networks
