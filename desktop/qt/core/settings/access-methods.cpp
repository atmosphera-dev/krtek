// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/access-methods.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::settings {
namespace {

// In the order of the page.
QList<AccessMethod> allMethods(const AccessMethods &methods) {
    return QList{methods.direct, methods.bridges, methods.encryptedDnsProxy,
                 methods.domainFronting} +
           methods.custom;
}

QStringList domainFrontingHelp(const Catalog &catalog) {
    const TextArguments name(QVariantMap{{u"domainFronting"_s, u"Domain fronting"_s}});
    return {
        catalog.text(
            translatable("api-access-methods-view",
                         "The app communicates with a Mullvad API server via %(domainFronting)s."),
            name),
        catalog.text(translatable("api-access-methods-view",
                                  "With the %(domainFronting)s access method, the app reaches the "
                                  "Mullvad API via a CDN, mixing the traffic with a lot of other "
                                  "internet traffic, making it more difficult to censor."),
                     name),
        catalog.text(translatable("api-access-methods-view",
                                  "This can be useful when direct access and other methods are "
                                  "blocked by censorship.")),
        catalog.text(translatable("api-access-methods-view",
                                  "The CDN used is Datapacket’s CDN77. The CDN can only observe "
                                  "the proxied TLS traffic, not the contents."))};
}

QString helpIcon(BuiltInMethod method) {
    switch (method) {
    case BuiltInMethod::Direct:
        return u"language"_s;
    case BuiltInMethod::Bridges:
        return u"device-hub"_s;
    case BuiltInMethod::EncryptedDnsProxy:
        return u"dns"_s;
    case BuiltInMethod::DomainFronting:
        return u"account-tree"_s;
    case BuiltInMethod::Unknown:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

QStringList helpFor(BuiltInMethod method, const Catalog &catalog) {
    switch (method) {
    case BuiltInMethod::Unknown:
        return {};
    case BuiltInMethod::Direct:
        return {catalog.text(translatable(
                    "api-access-methods-view",
                    "With the “Direct” method, the app communicates with a Mullvad API server "
                    "directly without any intermediate proxies.")),
                catalog.text(
                    translatable("api-access-methods-view",
                                 "This can be useful when you are not affected by censorship."))};
    case BuiltInMethod::Bridges:
        return {catalog.text(translatable(
                    "api-access-methods-view",
                    "With the “Mullvad bridges” method, the app communicates with a Mullvad API "
                    "server via a Mullvad bridge server. It does this by sending the traffic "
                    "obfuscated by Shadowsocks.")),
                catalog.text(translatable("api-access-methods-view",
                                          "This can be useful if the API is censored but Mullvad’s "
                                          "bridge servers are not."))};
    case BuiltInMethod::EncryptedDnsProxy:
        return {catalog.text(translatable(
                    "api-access-methods-view",
                    "With the “Encrypted DNS proxy” method, the app will communicate with our "
                    "Mullvad API through a proxy address. It does this by retrieving an address "
                    "from a DNS over HTTPS (DoH) server and then using that to reach our API "
                    "servers.")),
                catalog.text(translatable(
                    "api-access-methods-view",
                    "If you are not connected to our VPN, then the Encrypted DNS proxy will use "
                    "your own non-VPN IP when connecting. The DoH servers are hosted by one of the "
                    "following providers: Quad9 or Cloudflare."))};
    case BuiltInMethod::DomainFronting:
        return domainFrontingHelp(catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

QString statusText(const AccessTest &test, bool isInUse, const Catalog &catalog) {
    if (test.isRunning)
        return catalog.text(translatable("api-access-methods-view", "Testing..."));
    if (test.isReachable)
        return *test.isReachable
                   ? catalog.text(translatable("api-access-methods-view", "API reachable"))
                   : catalog.text(translatable("api-access-methods-view", "API unreachable"));
    return isInUse ? catalog.text(translatable("api-access-methods-view", "In use")) : QString();
}

} // namespace

QList<AccessMethodRow> accessMethodRows(const AccessMethods &methods, const QString &idInUse,
                                        const QHash<QString, AccessTest> &tests,
                                        const Catalog &catalog) {
    QList<AccessMethodRow> rows;
    for (const auto &method : allMethods(methods)) {
        const auto *builtIn = std::get_if<BuiltInMethod>(&method.method);
        const auto test = tests.value(method.id);
        const bool isInUse = method.id == idInUse;
        rows << AccessMethodRow{.key = method.id,
                                .name = method.name,
                                .help = builtIn ? helpFor(*builtIn, catalog) : QStringList(),
                                .helpIcon = builtIn ? helpIcon(*builtIn) : QString(),
                                .hasDnsWarning =
                                    builtIn && *builtIn == BuiltInMethod::EncryptedDnsProxy,
                                .isOn = method.enabled,
                                .isInUse = isInUse,
                                .isOwn = !builtIn,
                                .status = statusText(test, isInUse, catalog),
                                .isTesting = test.isRunning,
                                .hasResult = !test.isRunning && test.isReachable.has_value(),
                                .isReachable = test.isReachable.value_or(false)};
    }
    return rows;
}

std::optional<AccessMethod> findAccessMethod(const AccessMethods &methods, const QString &id) {
    const auto all = allMethods(methods);
    const auto method = std::ranges::find(all, id, &AccessMethod::id);
    return method == all.end() ? std::nullopt : std::optional(*method);
}

} // namespace krtek::settings
