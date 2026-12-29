// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>

#include <optional>

namespace krtek {
Q_NAMESPACE

// The pages of the right column.
enum class Route {
    Launch,
    Login,
    TooManyDevices,
    Main,
    ConnectionDetails,
    ActiveFeatures,
    WireGuardSettings,
    WireGuardRanges,
    WireGuardAutoSwitch,
    LocalNetworkSharing,
    LocalNetworkRule,
    SplitDns,
    SplitDnsEditor,
    RedeemVoucher,
    VoucherSuccess,
    Expired,
    TimeAdded,
    SetupFinished,
    Settings,
    SelectLanguage,
    Account,
    DeleteAccount,
    DeleteAccountConfirmation,
    AccountDeleted,
    UserInterfaceSettings,
    MultihopSettings,
    VpnSettings,
    DaitaSettings,
    UdpOverTcp,
    Shadowsocks,
    SplitTunneling,
    ApiAccessMethods,
    SettingsImport,
    SettingsTextImport,
    EditApiAccessMethods,
    AutoConnect,
    Ping,
    DnsCheck,
    PrivacyPolicy,
    Support,
    ProblemReport,
    SelectLocation,
    Filter,
    AppInfo,
    Changelog,
    AppUpgrade,
    ManageDevices,
    AntiCensorship,
    WireguardPort,
    Lwo,
};
Q_ENUM_NS(Route)

// How a page takes the place of another one.
enum class PageTransition { None, Show, Dismiss, Push, Pop };
Q_ENUM_NS(PageTransition)

// How far a page is from its place, as a part of its own size.
struct PageOffset {
    Q_GADGET
    Q_PROPERTY(qreal x MEMBER x)
    Q_PROPERTY(qreal y MEMBER y)

public:
    qreal x = 0;
    qreal y = 0;

    bool operator==(const PageOffset &) const = default;
};

// The way of a page while another one takes its place. The page that covers the other is in front.
struct PageSlide {
    Q_GADGET
    Q_PROPERTY(krtek::PageOffset from MEMBER from)
    Q_PROPERTY(krtek::PageOffset to MEMBER to)
    Q_PROPERTY(bool inFront MEMBER inFront)

public:
    PageOffset from{};
    PageOffset to{};
    bool inFront = false;

    bool operator==(const PageSlide &) const = default;
};

// `leaving`: for the old page, and otherwise for the new one.
PageSlide pageSlide(PageTransition transition, bool leaving);

PageTransition oppositeTransition(PageTransition transition);

// The page that the app opens on. A Mullvad login is not needed for it.
Route navigationBase(bool connectedToDaemon);

// Where to go when the page that the app opens on has changed, or nothing to stay. A change that waits
// for the daemon keeps its page, but never opens one.
std::optional<Route> baseToOpen(Route previousBase, Route base, bool keepingPage);

// For a page that opens because the state has changed.
PageTransition stateTransition(Route from, Route to);

// The top left corner shows Krtek on the pages that the app opens on, and Back on every other.
bool hasBackButton(Route route);

// Escape, Alt+Left and Alt+[. Escape is not about the page while a dialog is open, while an input
// method uses it, or when a field has used it already.
bool isBackKey(int key, Qt::KeyboardModifiers modifiers, bool isComposing, bool isUsed,
               bool dialogOpen);

} // namespace krtek
