// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

#include <optional>

namespace krtek::networks {

// The one spelling of a domain, in ASCII and with the final dot, or nothing if it isn't one. The
// service has the last word when saving; test/fixtures/split_dns_names.json keeps them the same.
std::optional<QString> normalizeDomain(const QString &input);

// Without the final dot. A stored value that isn't valid is shown as it is, to be repaired.
QString domainText(const QString &domain);

// A complete name to look up. Unlike in split DNS, it can't start with a dot.
std::optional<QString> normalizeDomainName(const QString &input);

QString withoutFinalDot(const QString &domain);

} // namespace krtek::networks
