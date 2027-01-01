// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "row-list.h"
#include "session.h"
#include "settings/dns-editing.h"
#include "settings/settings-texts.h"
#include "settings/vpn-page.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Mullvad settings".
class VpnSettingsController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::settings::VpnPage state READ state NOTIFY changed)
    Q_PROPERTY(bool launchesApp READ launchesApp NOTIFY changed)
    Q_PROPERTY(krtek::RowList *blockers READ blockers CONSTANT)
    Q_PROPERTY(bool showsBlockers READ showsBlockers NOTIFY changed)

    // The servers of "Use custom DNS server".
    Q_PROPERTY(krtek::RowList *addresses READ addresses CONSTANT)
    Q_PROPERTY(bool customDns READ customDns NOTIFY dnsChanged)
    Q_PROPERTY(bool canUseCustomDns READ canUseCustomDns NOTIFY dnsChanged)
    Q_PROPERTY(bool showsAddresses READ showsAddresses NOTIFY dnsChanged)
    Q_PROPERTY(bool addsAddress READ addsAddress NOTIFY dnsChanged)
    Q_PROPERTY(bool newAddressIsInvalid READ newAddressIsInvalid NOTIFY dnsChanged)
    Q_PROPERTY(bool asksForPrivateAddress READ asksForPrivateAddress NOTIFY dnsChanged)

public:
    VpnSettingsController(Session &session, const PageEntry &entry);

    const settings::VpnPage &state() const { return m_state; }
    bool launchesApp() const { return m_session.startUp.launchesApp(); }
    RowList *blockers() { return &m_blockers; }
    bool showsBlockers() const { return m_showsBlockers; }

    RowList *addresses() { return &m_addresses; }
    bool customDns() const { return m_dns.isOn(); }
    bool canUseCustomDns() const { return m_dns.isAvailable(); }
    bool showsAddresses() const { return m_dns.isOpen(); }
    bool addsAddress() const { return m_dns.isAdding(); }
    bool newAddressIsInvalid() const { return m_dns.isAdding() && m_dns.isInvalid(); }
    bool asksForPrivateAddress() const { return m_dns.asks(); }

    Q_INVOKABLE void setLaunchesApp(bool on) { m_session.startUp.setLaunchesApp(on); }
    Q_INVOKABLE void showBlockers(bool shown);
    Q_INVOKABLE void setBlocker(int row, bool on);
    Q_INVOKABLE void setIpv6(bool on) { m_session.mullvadSettings.setEnableIpv6(on); }
    Q_INVOKABLE void setQuantumResistant(bool on) {
        m_session.mullvadSettings.setQuantumResistant(on);
    }
    Q_INVOKABLE void chooseIpVersion(int position);
    Q_INVOKABLE QString digitsOf(const QString &text) const { return settings::digitsOf(text); }
    Q_INVOKABLE bool isMtu(const QString &text) const { return settings::mtuOf(text).has_value(); }
    Q_INVOKABLE void setMtu(const QString &text);
    Q_INVOKABLE void openAntiCensorship() { m_session.navigation.push(Route::AntiCensorship); }
    Q_INVOKABLE void openOverrides() { m_session.navigation.push(Route::SettingsImport); }

    Q_INVOKABLE void setCustomDns(bool on) { m_dns.setOn(on); }
    Q_INVOKABLE void addAddress() { m_dns.add(); }
    Q_INVOKABLE void editAddress(int row) { m_dns.edit(row); }
    Q_INVOKABLE void removeAddress(int row) { m_dns.remove(row); }
    Q_INVOKABLE void typeAddress() { m_dns.onTyped(); }
    Q_INVOKABLE void saveAddress(const QString &address) { m_dns.submit(address); }
    Q_INVOKABLE void leaveAddress() { m_dns.leave(); }
    Q_INVOKABLE void usePrivateAddress() { m_dns.confirm(); }
    Q_INVOKABLE void refusePrivateAddress() { m_dns.refuse(); }

signals:
    void changed();
    void dnsChanged();
    // About the last one that was chosen.
    void mtuNotSaved();

private:
    void update();
    void updateDns();

    Session &m_session;
    const quint64 m_pageId;
    settings::VpnPage m_state;
    settings::DnsEditing m_dns;
    int m_lastMtu = 0; // which change of it was the last one
    RowsOf<settings::BlockerRow> m_blockers;
    RowsOf<settings::AddressRow> m_addresses;
    bool m_showsBlockers;
};

} // namespace krtek::app
