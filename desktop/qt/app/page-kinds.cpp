// SPDX-License-Identifier: GPL-3.0-or-later
#include "page-kinds.h"

#include "active-features-controller.h"
#include "auto-switch-controller.h"
#include "connection-details-controller.h"
#include "dns-check-controller.h"
#include "launch-controller.h"
#include "local-network-controller.h"
#include "main-controller.h"
#include "ping-controller.h"
#include "placeholder-controller.h"
#include "privacy-policy-controller.h"
#include "ranges-controller.h"
#include "rule-controller.h"
#include "split-dns-controller.h"
#include "split-dns-editor-controller.h"
#include "wireguard-controller.h"

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

template <typename Controller> PageKind page(const QString &file) {
    return {file, [](Session &session, const PageEntry &) {
                return std::make_unique<Controller>(session);
            }};
}

// For pages that are about something, for example a rule: the controller also gets the entry.
template <typename Controller> PageKind pageAbout(const QString &file) {
    return {file, [](Session &session, const PageEntry &entry) {
                return std::make_unique<Controller>(session, entry);
            }};
}

} // namespace

PageKind pageKind(Route route) {
    switch (route) {
    case Route::Launch:
        return page<LaunchController>(u"LaunchPage.qml"_s);
    case Route::Main:
        return page<MainController>(u"MainPage.qml"_s);
    case Route::ActiveFeatures:
        return page<ActiveFeaturesController>(u"ActiveFeaturesPage.qml"_s);
    case Route::ConnectionDetails:
        return page<ConnectionDetailsController>(u"ConnectionDetailsPage.qml"_s);
    case Route::WireGuardSettings:
        return page<WireGuardController>(u"WireGuardPage.qml"_s);
    case Route::WireGuardRanges:
        return page<RangesController>(u"RangesPage.qml"_s);
    case Route::WireGuardAutoSwitch:
        return page<AutoSwitchController>(u"AutoSwitchPage.qml"_s);
    case Route::LocalNetworkSharing:
        return page<LocalNetworkController>(u"LocalNetworkPage.qml"_s);
    case Route::LocalNetworkRule:
        return pageAbout<RuleController>(u"RulePage.qml"_s);
    case Route::SplitDns:
        return page<SplitDnsController>(u"SplitDnsPage.qml"_s);
    case Route::SplitDnsEditor:
        return pageAbout<SplitDnsEditorController>(u"SplitDnsEditorPage.qml"_s);
    case Route::Ping:
        return page<PingController>(u"PingPage.qml"_s);
    case Route::DnsCheck:
        return page<DnsCheckController>(u"DnsCheckPage.qml"_s);
    case Route::PrivacyPolicy:
        return page<PrivacyPolicyController>(u"PrivacyPolicyPage.qml"_s);
    default:
        // Not made yet. The last one of them takes the placeholder away.
        return pageAbout<PlaceholderController>(u"PlaceholderPage.qml"_s);
    }
}

} // namespace krtek::app
