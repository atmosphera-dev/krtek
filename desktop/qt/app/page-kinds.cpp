// SPDX-License-Identifier: GPL-3.0-or-later
#include "page-kinds.h"

#include "access-method-controller.h"
#include "account-controller.h"
#include "active-features-controller.h"
#include "api-access-controller.h"
#include "app-info-controller.h"
#include "auto-connect-controller.h"
#include "add-time-controller.h"
#include "connection-details-controller.h"
#include "delete-account-controller.h"
#include "interface-controller.h"
#include "filter-controller.h"
#include "launch-controller.h"
#include "login-controller.h"
#include "main-controller.h"
#include "manage-devices-controller.h"
#include "obfuscation-controllers.h"
#include "overrides-controllers.h"
#include "placeholder-controller.h"
#include "relay-choice-controller.h"
#include "select-location-controller.h"
#include "settings-controller.h"
#include "too-many-devices-controller.h"
#include "vpn-settings-controller.h"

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
    case Route::Login:
        return page<LoginController>(u"LoginPage.qml"_s);
    case Route::TooManyDevices:
        return page<TooManyDevicesController>(u"TooManyDevicesPage.qml"_s);
    case Route::Account:
        return page<AccountController>(u"AccountPage.qml"_s);
    case Route::ManageDevices:
        return page<ManageDevicesController>(u"ManageDevicesPage.qml"_s);
    case Route::DeleteAccount:
        return page<DeleteAccountController>(u"DeleteAccountPage.qml"_s);
    case Route::DeleteAccountConfirmation:
        return page<DeletionController>(u"DeletionPage.qml"_s);
    case Route::AccountDeleted:
        return page<AccountDeletedController>(u"AccountDeletedPage.qml"_s);
    case Route::Expired:
        return page<AddTimeController>(u"AddTimePage.qml"_s);
    case Route::RedeemVoucher:
        return page<VoucherController>(u"VoucherPage.qml"_s);
    case Route::VoucherSuccess:
    case Route::TimeAdded:
        return pageAbout<TimeAddedController>(u"TimeAddedPage.qml"_s);
    case Route::SetupFinished:
        return page<SetupFinishedController>(u"SetupFinishedPage.qml"_s);
    case Route::Settings:
        return page<SettingsController>(u"SettingsPage.qml"_s);
    case Route::AutoConnect:
        return page<AutoConnectController>(u"AutoConnectPage.qml"_s);
    case Route::VpnSettings:
        return pageAbout<VpnSettingsController>(u"VpnSettingsPage.qml"_s);
    case Route::DaitaSettings:
        return page<RelayChoiceController>(u"DaitaPage.qml"_s);
    case Route::MultihopSettings:
        return page<RelayChoiceController>(u"MultihopPage.qml"_s);
    case Route::AntiCensorship:
        return page<AntiCensorshipController>(u"AntiCensorshipPage.qml"_s);
    case Route::WireguardPort:
    case Route::Lwo:
    case Route::Shadowsocks:
    case Route::UdpOverTcp:
        return pageAbout<PortController>(u"PortPage.qml"_s);
    case Route::ApiAccessMethods:
        return page<ApiAccessController>(u"ApiAccessPage.qml"_s);
    case Route::EditApiAccessMethods:
        return pageAbout<AccessMethodController>(u"AccessMethodPage.qml"_s);
    case Route::UserInterfaceSettings:
        return page<InterfaceController>(u"InterfacePage.qml"_s);
    case Route::SelectLanguage:
        return page<InterfaceController>(u"LanguagePage.qml"_s);
    case Route::SelectLocation:
        return pageAbout<SelectLocationController>(u"SelectLocationPage.qml"_s);
    case Route::Filter:
        return pageAbout<FilterController>(u"FilterPage.qml"_s);
    case Route::AppInfo:
        return page<AppInfoController>(u"AppInfoPage.qml"_s);
    case Route::Changelog:
        return page<AppInfoController>(u"ChangelogPage.qml"_s);
    case Route::SettingsImport:
        return page<OverridesController>(u"OverridesPage.qml"_s);
    case Route::SettingsTextImport:
        return page<OverridesTextController>(u"OverridesTextPage.qml"_s);
    default:
        // Not made yet. The last one of them takes the placeholder away.
        return pageAbout<PlaceholderController>(u"PlaceholderPage.qml"_s);
    }
}

} // namespace krtek::app
