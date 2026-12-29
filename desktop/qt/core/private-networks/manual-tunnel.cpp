// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/manual-tunnel.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::networks {

const QList<ManualField> &manualFields() {
    static const QList<ManualField> fields{
        {.name = u"privateKey"_s,
         .text = &ManualTunnel::privateKey,
         .isRequired = true,
         .isSecret = true},
        {.name = u"addresses"_s, .text = &ManualTunnel::addresses, .isRequired = true},
        {.name = u"dns"_s, .text = &ManualTunnel::dns},
        {.name = u"mtu"_s, .text = &ManualTunnel::mtu},
        {.name = u"publicKey"_s, .text = &ManualTunnel::publicKey, .isRequired = true},
        {.name = u"presharedKey"_s, .text = &ManualTunnel::presharedKey, .isSecret = true},
        {.name = u"allowedIps"_s, .text = &ManualTunnel::allowedIps, .isRequired = true},
        {.name = u"endpoint"_s, .text = &ManualTunnel::endpoint, .isRequired = true},
        {.name = u"keepalive"_s, .text = &ManualTunnel::keepalive},
    };
    return fields;
}

QString manualFieldLabel(const QString &name, const Catalog &catalog) {
    if (name == "privateKey"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "Private key"));
    if (name == "addresses"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "Tunnel addresses"));
    if (name == "dns"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "DNS (optional)"));
    if (name == "mtu"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "MTU (optional)"));
    if (name == "publicKey"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "Peer public key"));
    if (name == "presharedKey"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "Preshared key (optional)"));
    if (name == "allowedIps"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "Allowed IPs"));
    if (name == "endpoint"_L1)
        return catalog.text(translatable("wireguard-tunnel-feature", "Peer endpoint"));
    Q_ASSERT(name == "keepalive"_L1);
    return catalog.text(
        translatable("wireguard-tunnel-feature", "Persistent keepalive (optional)"));
}

ManualTunnel readManualTunnel(const QVariantMap &form) {
    ManualTunnel typed;
    for (const ManualField &field : manualFields())
        typed.*field.text = form.value(field.name).toString();
    return typed;
}

ManualProgress manualProgress(const ManualTunnel &typed) {
    return {.isStarted = std::ranges::any_of(
                manualFields(),
                [&typed](const ManualField &field) { return !(typed.*field.text).isEmpty(); }),
            .isComplete = std::ranges::none_of(manualFields(), [&typed](const ManualField &field) {
                return field.isRequired && (typed.*field.text).trimmed().isEmpty();
            })};
}

} // namespace krtek::networks
