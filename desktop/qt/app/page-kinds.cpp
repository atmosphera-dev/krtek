// SPDX-License-Identifier: GPL-3.0-or-later
#include "page-kinds.h"

#include "account-controller.h"
#include "active-features-controller.h"
#include "add-time-controller.h"
#include "connection-details-controller.h"
#include "delete-account-controller.h"
#include "launch-controller.h"
#include "login-controller.h"
#include "main-controller.h"
#include "manage-devices-controller.h"
#include "placeholder-controller.h"
#include "problem-report-controller.h"
#include "split-tunneling-controller.h"
#include "too-many-devices-controller.h"
#include "update-controller.h"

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
    case Route::SplitTunneling:
        return page<SplitTunnelingController>(u"SplitTunnelingPage.qml"_s);
    case Route::ProblemReport:
        return pageAbout<ProblemReportController>(u"ProblemReportPage.qml"_s);
    case Route::AppUpgrade:
        return page<UpdateController>(u"UpdatePage.qml"_s);
    default:
        // Not made yet. The last one of them takes the placeholder away.
        return pageAbout<PlaceholderController>(u"PlaceholderPage.qml"_s);
    }
}

} // namespace krtek::app
