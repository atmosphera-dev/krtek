// SPDX-License-Identifier: GPL-3.0-or-later
// The fields of a method to reach Mullvad's API that the user makes.
#pragma once

#include "catalog.h"
#include "settings-state.h"

#include <QStringList>

namespace krtek::proxies {
Q_NAMESPACE

using settings::AccessMethod;
using settings::NameError;

enum class ProxyType { Shadowsocks, Socks5Remote, Socks5Local };
Q_ENUM_NS(ProxyType)

// What the user can type. Which of them are on the page depends on the type.
enum class ProxyField { Name, Address, Port, Password, Username, LocalPort };
Q_ENUM_NS(ProxyField)

// What is in the fields, also while it isn't complete or wrong.
struct ProxyFields {
    Q_GADGET
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(krtek::proxies::ProxyType type MEMBER type)
    Q_PROPERTY(QString address MEMBER address)
    Q_PROPERTY(QString port MEMBER port)
    Q_PROPERTY(QString password MEMBER password)
    Q_PROPERTY(QString cipher MEMBER cipher)
    Q_PROPERTY(bool hasLogin MEMBER hasLogin)
    Q_PROPERTY(QString username MEMBER username)
    Q_PROPERTY(QString localPort MEMBER localPort)
    Q_PROPERTY(bool usesUdp MEMBER usesUdp)
    Q_PROPERTY(bool knowsProtocol READ knowsProtocol)

public:
    QString name{};
    ProxyType type = ProxyType::Shadowsocks;
    QString address{};
    QString port{};
    QString password{};
    QString cipher{};      // with Shadowsocks
    bool hasLogin = false; // with Socks5Remote
    QString username{};    // the same
    QString localPort{};   // with Socks5Local
    bool usesUdp = false;  // the same
    // Neither UDP nor TCP, from a newer service. It stays until the user chooses one of them.
    std::optional<int> unknownProtocol{};

    bool knowsProtocol() const { return !unknownProtocol; }

    bool operator==(const ProxyFields &) const = default;
};

class AccessMethodForm {
public:
    // Without a method it is about a new one.
    AccessMethodForm(const std::optional<AccessMethod> &method, const QStringList &ciphers);

    const ProxyFields &fields() const { return m_fields; }
    const QStringList &ciphers() const { return m_ciphers; }
    // They can come later than the page. The first one is taken then, which is no change by the user.
    void setCiphers(const QStringList &ciphers);
    // Names of other methods of the user.
    void setUsedNames(const QStringList &names);

    void type(ProxyField field, const QString &text);
    // The fields of another type start again with what was filled in the last time.
    void setType(ProxyType type);
    void setCipher(const QString &cipher);
    void setHasLogin(bool hasLogin);
    void setUsesUdp(bool usesUdp);

    bool isWrong(ProxyField field) const { return m_wrong.contains(field); }
    // The one that became wrong last.
    std::optional<ProxyField> shownProblem() const;
    bool hasChanges() const { return m_fields != m_first; }
    bool isComplete() const;
    // Once it is complete. The id is that of the method that is changed.
    AccessMethod method() const;

private:
    bool isValid(ProxyField field) const;
    // An empty field is not wrong, only not filled in.
    bool hasProblem(ProxyField field) const;
    void check(ProxyField field);
    // Everything of the proxy that has to be there is there. It can be wrong.
    bool isFilled() const;
    void keepIfFilled();

    // With the last proxy that was filled in, for when the user comes back to its type.
    AccessMethod m_method;
    QStringList m_ciphers;
    QStringList m_usedNames;
    ProxyFields m_first;
    ProxyFields m_fields;
    // What the user typed and is wrong, the latest at the end.
    QList<ProxyField> m_wrong;
};

// In the order of the enum.
QStringList proxyTypeNames(const Catalog &catalog);

// What can be wrong with a field, and what the service can say when it doesn't take the method.
QString problemText(ProxyField field, const Catalog &catalog);
QString problemText(NameError error, const Catalog &catalog);
// All of them, for the room that they need.
QStringList problemTexts(const Catalog &catalog);

} // namespace krtek::proxies
