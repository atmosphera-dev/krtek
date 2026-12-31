// SPDX-License-Identifier: GPL-3.0-or-later
// The values of core that the controllers give to QML.
#pragma once

#include "account/account-page.h"
#include "account/add-time-page.h"
#include "account/delete-account.h"
#include "account/login-page.h"
#include "account/voucher-page.h"
#include "desktop/problem-report-page.h"
#include "desktop/split-tunneling-page.h"
#include "desktop/update-page.h"
#include "home/connection-details.h"
#include "home/frame.h"
#include "home/main-page.h"
#include "home/notice-content.h"
#include "locations/enums.h"
#include "navigation-guard.h"
#include "navigation-rules.h"
#include "private-networks/rules-page.h"
#include "private-networks/split-dns-page.h"
#include "private-networks/tunnel-page.h"
#include "row-list.h"
#include "settings/access-method-form.h"
#include "settings/app-info-page.h"
#include "settings/obfuscation-pages.h"
#include "settings/overrides-page.h"
#include "settings/vpn-page.h"
#include "tools/tool-pages.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The enums of krtek::home, as `Words.Box`.
struct Words {
    Q_GADGET
    QML_FOREIGN_NAMESPACE(krtek::home)
    QML_NAMED_ELEMENT(Words)
};

struct HeroForQml {
    Q_GADGET
    QML_FOREIGN(krtek::home::Hero)
    QML_ANONYMOUS
};

struct AccountPillForQml {
    Q_GADGET
    QML_FOREIGN(krtek::home::AccountPill)
    QML_ANONYMOUS
};

struct NoticeForQml {
    Q_GADGET
    QML_FOREIGN(krtek::home::NoticeContent)
    QML_ANONYMOUS
};

struct TroubleshootingForQml {
    Q_GADGET
    QML_FOREIGN(krtek::home::Troubleshooting)
    QML_ANONYMOUS
};

struct MainPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::home::MainPage)
    QML_ANONYMOUS
};

struct ConnectionDetailsForQml {
    Q_GADGET
    QML_FOREIGN(krtek::home::ConnectionDetails)
    QML_ANONYMOUS
};

struct LoginPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::account::LoginPage)
    QML_ANONYMOUS
};

struct AccountPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::account::AccountPage)
    QML_ANONYMOUS
};

struct AddTimePageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::account::AddTimePage)
    QML_ANONYMOUS
};

struct VoucherPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::account::VoucherPage)
    QML_ANONYMOUS
};

struct DeletionWarningForQml {
    Q_GADGET
    QML_FOREIGN(krtek::account::DeletionWarning)
    QML_ANONYMOUS
};

struct PageOffsetForQml {
    Q_GADGET
    QML_FOREIGN(krtek::PageOffset)
    QML_ANONYMOUS
};

struct PageSlideForQml {
    Q_GADGET
    QML_FOREIGN(krtek::PageSlide)
    QML_VALUE_TYPE(pageSlide)
};

// The enums of krtek::networks, as `Networks.WireGuardStep.Review`.
struct NetworksForQml {
    Q_GADGET
    QML_FOREIGN_NAMESPACE(krtek::networks)
    QML_NAMED_ELEMENT(Networks)
};

// The enums of krtek::proxies, as `Proxies.Shadowsocks`.
struct ProxiesForQml {
    Q_GADGET
    QML_FOREIGN_NAMESPACE(krtek::proxies)
    QML_NAMED_ELEMENT(Proxies)
};

// The enums of krtek::locations, as `Locations.Place`.
struct LocationsForQml {
    Q_GADGET
    QML_FOREIGN_NAMESPACE(krtek::locations)
    QML_NAMED_ELEMENT(Locations)
};

struct LeaveQuestionForQml {
    Q_GADGET
    QML_FOREIGN(krtek::LeaveQuestion)
    QML_NAMED_ELEMENT(LeaveQuestion)
    QML_UNCREATABLE("C++ makes it")
};

struct TunnelPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::TunnelPage)
    QML_ANONYMOUS
};

struct ReviewPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::ReviewPage)
    QML_ANONYMOUS
};

struct ConditionsPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::ConditionsPage)
    QML_ANONYMOUS
};

struct GroupRowForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::GroupRow)
    QML_ANONYMOUS
};

struct RulesPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::RulesPage)
    QML_ANONYMOUS
};

struct RulePageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::RulePage)
    QML_ANONYMOUS
};

struct SplitDnsPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::SplitDnsPage)
    QML_ANONYMOUS
};

struct SplitDnsFieldsForQml {
    Q_GADGET
    QML_FOREIGN(krtek::networks::SplitDnsFields)
    QML_ANONYMOUS
};

struct PingPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::tools::PingPage)
    QML_ANONYMOUS
};

struct DnsCheckPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::tools::DnsCheckPage)
    QML_ANONYMOUS
};

struct RowListForQml {
    Q_GADGET
    QML_FOREIGN(krtek::RowList)
    QML_ANONYMOUS
};

struct VpnPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::settings::VpnPage)
    QML_ANONYMOUS
};

struct PortPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::settings::PortPage)
    QML_ANONYMOUS
};

struct OverridesPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::settings::OverridesPage)
    QML_ANONYMOUS
};

struct AppInfoPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::settings::AppInfoPage)
    QML_ANONYMOUS
};

struct ProxyFieldsForQml {
    Q_GADGET
    QML_FOREIGN(krtek::proxies::ProxyFields)
    QML_ANONYMOUS
};

struct SplitTunnelingPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::desktop::SplitTunnelingPage)
    QML_ANONYMOUS
};

struct AppDialogForQml {
    Q_GADGET
    QML_FOREIGN(krtek::desktop::AppDialog)
    QML_ANONYMOUS
};

struct ProblemReportPageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::desktop::ProblemReportPage)
    QML_ANONYMOUS
};

struct UpdatePageForQml {
    Q_GADGET
    QML_FOREIGN(krtek::desktop::UpdatePage)
    QML_ANONYMOUS
};

struct DetailForQml {
    Q_GADGET
    QML_FOREIGN(krtek::tools::Detail)
    QML_ANONYMOUS
};

} // namespace krtek::app
