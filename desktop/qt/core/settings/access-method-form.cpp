// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/access-method-form.h"

#include "settings/loose-address.h"
#include "settings/settings-texts.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::proxies {
namespace {

using settings::Proxy;
using settings::Shadowsocks;
using settings::Socks5Local;
using settings::Socks5Remote;
using settings::SocksLogin;

QString portText(uint port) {
    return port == 0 ? QString() : QString::number(port);
}

// As the field shows it: only the number.
QString typedPort(const QString &text) {
    QString digits = settings::digitsOf(text);
    while (digits.size() > 1 && digits.startsWith(u'0'))
        digits.removeFirst();
    return digits;
}

bool isPort(const QString &text) {
    bool isNumber = false;
    const uint port = text.toUInt(&isNumber);
    return isNumber && port > 0 && port <= 65535;
}

void fill(ProxyFields &fields, const Shadowsocks &proxy) {
    fields.type = ProxyType::Shadowsocks;
    fields.address = proxy.ip;
    fields.port = portText(proxy.port);
    fields.password = proxy.password;
    fields.cipher = proxy.cipher;
}

void fill(ProxyFields &fields, const Socks5Remote &proxy) {
    fields.type = ProxyType::Socks5Remote;
    fields.address = proxy.ip;
    fields.port = portText(proxy.port);
    fields.hasLogin = proxy.login.has_value();
    fields.username = proxy.login ? proxy.login->username : QString();
    fields.password = proxy.login ? proxy.login->password : QString();
}

void fill(ProxyFields &fields, const Socks5Local &proxy) {
    fields.type = ProxyType::Socks5Local;
    fields.address = proxy.remoteIp;
    fields.port = portText(proxy.remotePort);
    fields.localPort = portText(proxy.localPort);
    fields.usesUdp = proxy.remoteProtocol == tunnel::Protocol::Udp;
    if (proxy.remoteProtocol == tunnel::Protocol::Unknown)
        fields.unknownProtocol = proxy.unknownProtocol;
}

ProxyFields fieldsOf(const AccessMethod &method) {
    ProxyFields fields{.name = method.name};
    if (const auto *proxy = std::get_if<Proxy>(&method.method))
        std::visit([&fields](const auto &kind) { fill(fields, kind); }, *proxy);
    return fields;
}

QString ProxyFields::*memberOf(ProxyField field) {
    switch (field) {
    case ProxyField::Name:
        return &ProxyFields::name;
    case ProxyField::Address:
        return &ProxyFields::address;
    case ProxyField::Port:
        return &ProxyFields::port;
    case ProxyField::Password:
        return &ProxyFields::password;
    case ProxyField::Username:
        return &ProxyFields::username;
    case ProxyField::LocalPort:
        return &ProxyFields::localPort;
    }
    Q_UNREACHABLE_RETURN(nullptr);
}

// The fields of the proxy that can't stay empty.
QList<ProxyField> neededFields(const ProxyFields &fields) {
    using enum ProxyField;
    switch (fields.type) {
    case ProxyType::Shadowsocks:
        return {Address, Port};
    case ProxyType::Socks5Remote:
        return fields.hasLogin ? QList{Address, Port, Username, Password} : QList{Address, Port};
    case ProxyType::Socks5Local:
        return {LocalPort, Address, Port};
    }
    Q_UNREACHABLE_RETURN({});
}

tunnel::Protocol protocolOf(const ProxyFields &fields) {
    if (!fields.knowsProtocol())
        return tunnel::Protocol::Unknown;
    return fields.usesUdp ? tunnel::Protocol::Udp : tunnel::Protocol::Tcp;
}

Proxy proxyOf(const ProxyFields &fields) {
    switch (fields.type) {
    case ProxyType::Shadowsocks:
        return Shadowsocks{.ip = settings::withoutLeadingZeros(fields.address),
                           .port = fields.port.toUInt(),
                           .password = fields.password,
                           .cipher = fields.cipher};
    case ProxyType::Socks5Remote:
        return Socks5Remote{.ip = settings::withoutLeadingZeros(fields.address),
                            .port = fields.port.toUInt(),
                            .login = fields.hasLogin
                                         ? std::optional(SocksLogin{.username = fields.username,
                                                                    .password = fields.password})
                                         : std::nullopt};
    case ProxyType::Socks5Local:
        return Socks5Local{.remoteIp = settings::withoutLeadingZeros(fields.address),
                           .remotePort = fields.port.toUInt(),
                           .remoteProtocol = protocolOf(fields),
                           .localPort = fields.localPort.toUInt(),
                           .unknownProtocol = fields.unknownProtocol.value_or(0)};
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace

AccessMethodForm::AccessMethodForm(const std::optional<AccessMethod> &method,
                                   const QStringList &ciphers)
    : m_method(method.value_or(AccessMethod{.enabled = true})), m_first(fieldsOf(m_method)),
      m_fields(m_first) {
    setCiphers(ciphers);
}

void AccessMethodForm::setCiphers(const QStringList &ciphers) {
    m_ciphers = ciphers;
    std::ranges::sort(
        m_ciphers, [](const QString &a, const QString &b) { return a.localeAwareCompare(b) < 0; });
    const QString first = m_ciphers.value(0);
    if (m_first.type == ProxyType::Shadowsocks && m_first.cipher.isEmpty())
        m_first.cipher = first;
    if (m_fields.type == ProxyType::Shadowsocks && m_fields.cipher.isEmpty())
        m_fields.cipher = first;
}

// Somebody else can take a name, or give it back, while the page is open.
void AccessMethodForm::setUsedNames(const QStringList &names) {
    m_usedNames = names;
    if (hasProblem(ProxyField::Name) != isWrong(ProxyField::Name))
        check(ProxyField::Name);
}

bool AccessMethodForm::isValid(ProxyField field) const {
    switch (field) {
    case ProxyField::Name:
        return !m_usedNames.contains(m_fields.name);
    case ProxyField::Address:
        return settings::addressKind(m_fields.address) != settings::AddressKind::Invalid;
    case ProxyField::Port:
        return isPort(m_fields.port);
    case ProxyField::LocalPort:
        return isPort(m_fields.localPort);
    case ProxyField::Password:
    case ProxyField::Username:
        return true;
    }
    Q_UNREACHABLE_RETURN(false);
}

bool AccessMethodForm::hasProblem(ProxyField field) const {
    return !(m_fields.*memberOf(field)).isEmpty() && !isValid(field);
}

void AccessMethodForm::check(ProxyField field) {
    m_wrong.removeAll(field);
    if (hasProblem(field))
        m_wrong << field;
}

void AccessMethodForm::type(ProxyField field, const QString &text) {
    const bool isNumber = field == ProxyField::Port || field == ProxyField::LocalPort;
    m_fields.*memberOf(field) = isNumber ? typedPort(text) : text;
    check(field);
    keepIfFilled();
}

void AccessMethodForm::setType(ProxyType type) {
    if (type == m_fields.type)
        return;
    const auto last = fieldsOf(m_method);
    ProxyFields fields = last.type == type ? last : ProxyFields{.type = type};
    fields.name = m_fields.name;
    m_fields = fields;
    m_wrong.removeIf([](ProxyField field) { return field != ProxyField::Name; });
    // What comes back can be wrong as it was before.
    for (const auto field : neededFields(m_fields))
        check(field);
    setCiphers(m_ciphers);
}

void AccessMethodForm::setCipher(const QString &cipher) {
    m_fields.cipher = cipher;
    keepIfFilled();
}

void AccessMethodForm::setHasLogin(bool hasLogin) {
    m_fields.hasLogin = hasLogin;
    keepIfFilled();
}

void AccessMethodForm::setUsesUdp(bool usesUdp) {
    m_fields.usesUdp = usesUdp;
    m_fields.unknownProtocol.reset();
    keepIfFilled();
}

bool AccessMethodForm::isFilled() const {
    return std::ranges::none_of(neededFields(m_fields), [this](ProxyField field) {
        return (m_fields.*memberOf(field)).isEmpty();
    });
}

void AccessMethodForm::keepIfFilled() {
    if (isFilled())
        m_method.method = proxyOf(m_fields);
}

std::optional<ProxyField> AccessMethodForm::shownProblem() const {
    return m_wrong.isEmpty() ? std::nullopt : std::optional(m_wrong.last());
}

bool AccessMethodForm::isComplete() const {
    const bool hasCipher = m_fields.type != ProxyType::Shadowsocks || !m_fields.cipher.isEmpty();
    return !m_fields.name.isEmpty() && isValid(ProxyField::Name) && hasCipher && isFilled() &&
           std::ranges::all_of(neededFields(m_fields),
                               [this](ProxyField field) { return isValid(field); });
}

AccessMethod AccessMethodForm::method() const {
    AccessMethod method = m_method;
    method.name = m_fields.name;
    method.method = proxyOf(m_fields);
    return method;
}

QStringList proxyTypeNames(const Catalog &catalog) {
    return {u"Shadowsocks"_s,
            catalog.text(translatable("api-access-methods-view", "SOCKS5 remote")),
            catalog.text(translatable("api-access-methods-view", "SOCKS5 local"))};
}

QString problemText(ProxyField field, const Catalog &catalog) {
    switch (field) {
    case ProxyField::Name:
        return catalog.text(
            translatable("api-access-methods-view",
                         "Please select a name for the access method not already in use."));
    case ProxyField::Address:
        return catalog.text(
            translatable("api-access-methods-view", "Please enter a valid IPv4 or IPv6 address."));
    case ProxyField::Port:
        return catalog.text(
            translatable("api-access-methods-view", "Please enter a valid remote server port."));
    case ProxyField::LocalPort:
        return catalog.text(
            translatable("api-access-methods-view", "Please enter a valid localhost port."));
    case ProxyField::Password:
    case ProxyField::Username:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

QString problemText(NameError error, const Catalog &catalog) {
    return error == NameError::AlreadyExists
               ? problemText(ProxyField::Name, catalog)
               : catalog.text(translatable("wireguard-tunnel-feature",
                                           "Could not save changes. Try again."));
}

QStringList problemTexts(const Catalog &catalog) {
    using enum ProxyField;
    return {problemText(Name, catalog), problemText(Address, catalog), problemText(Port, catalog),
            problemText(LocalPort, catalog), problemText(NameError::Failed, catalog)};
}

} // namespace krtek::proxies
