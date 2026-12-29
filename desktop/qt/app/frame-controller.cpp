// SPDX-License-Identifier: GPL-3.0-or-later
#include "frame-controller.h"

#include "account/account-routes.h"
#include "private-networks/editor-texts.h"

namespace krtek::app {

FrameController::FrameController(Session &session, QObject *parent)
    : QObject(parent), m_session(session) {
    connect(&session.home, &Home::changed, this, &FrameController::update);
    connect(&session.versions, &Versions::changed, this, &FrameController::update);
    connect(&session.service, &service::ServiceState::settingsChanged, this,
            &FrameController::update);
    connect(&session.service, &service::ServiceState::relayListChanged, this,
            &FrameController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &FrameController::update);
    connect(&session.navigation, &Navigation::shownChanged, this, &FrameController::pageChanged);
    update();
}

void FrameController::update() {
    const auto state = m_session.home.state();
    const Catalog &catalog = m_session.catalog;
    const auto &problem = m_session.wireGuard.problem();
    m_hero = home::hero(state, m_session.connection.place(), catalog);
    m_account = home::accountPill({.hasService = state.known,
                                   .access = state.access,
                                   .deviceName = m_session.account.deviceName(),
                                   .expiry = m_session.account.expiry(),
                                   .now = m_session.account.now()},
                                  catalog);
    const auto &mullvadProblem = m_session.connection.problem();
    m_notice = home::noticeContent(
        {.state = state,
         .mullvadProblem =
             mullvadProblem ? home::mullvadActionProblemText(*mullvadProblem, catalog) : QString(),
         .wireGuardProblem = networks::problemText(problem, catalog),
         .notification = home::appNotice(appNoticeInput(), catalog),
         .unblock = m_session.connection.unblockAction(),
         .busy = m_isLeaving || m_session.connection.isUnblocking()},
        catalog);
    m_hasUpdate = m_session.versions.info().suggested.has_value();
    // A dialog closes when its reason is gone.
    m_asksToUnblock = m_asksToUnblock && state.access == home::Access::DeviceRemoved;
    m_showsTroubleshooting =
        m_showsTroubleshooting && m_notice.sideAction == home::NoticeSideAction::Troubleshoot;
    emit changed();
}

home::AppNoticeInput FrameController::appNoticeInput() const {
    const auto &account = m_session.account;
    const auto &versions = m_session.versions;
    return {.tunnel = m_session.connection.state(),
            .settings = m_session.service.settings(),
            .portRanges = m_session.service.relayList().portRanges,
            .splitTunnelSupported = m_session.service.isSplitTunnelSupported(),
            .loggedOut = account.access() == home::Access::LoggedOut,
            .expiry = account.expiry(),
            .now = account.now(),
            .newDevice = account.newDevice(),
            .version = versions.current(),
            .consistent = versions.isConsistent(),
            .versionInfo = versions.info(),
            .updateDismissedForVersion = versions.dismissedUpdate(),
            .hasUnseenChanges = versions.hasUnseenChanges()};
}

bool FrameController::showsBack() const {
    return hasBackButton(m_session.navigation.shown().route);
}

void FrameController::goBack() {
    const Route current = m_session.navigation.current().route;
    // Leads back to the login by itself.
    if (current == Route::TooManyDevices)
        m_session.account.cancelLogin();
    else if (hasBackButton(current))
        m_session.navigation.goBack();
}

// Input methods and fields keep the keys that they use, and an open dialog gets all of them.
bool FrameController::pressKey(int key, int modifiers) {
    if (!isBackKey(key, Qt::KeyboardModifiers(modifiers), false, false, false))
        return false;
    goBack();
    return true;
}

void FrameController::openSettings() {
    m_session.navigation.openFromFrame(Route::Settings);
}

void FrameController::openAccount() {
    const auto state = m_session.home.state();
    if (state.access == home::Access::LoggedOut)
        return openLogin();
    if (state.access != home::Access::DeviceRemoved)
        return m_session.navigation.openFromFrame(Route::Account);
    if (!home::loginUnblocksInternet(state.mullvad))
        return leaveRemovedDevice();
    m_asksToUnblock = true;
    emit changed();
}

void FrameController::openLogin() {
    m_session.navigation.openFromFrame(Route::Login, account::loginRoutes);
}

void FrameController::unblockAndLogIn() {
    stayBlocked();
    leaveRemovedDevice();
}

void FrameController::stayBlocked() {
    m_asksToUnblock = false;
    emit changed();
}

// The old session ends before a new one can start.
void FrameController::leaveRemovedDevice() {
    if (m_isLeaving)
        return;
    m_isLeaving = true;
    update();
    const quint64 openPage = m_session.navigation.current().id;
    m_session.account.logOut(account::LogoutSource::DeviceRevoked)
        .then(this, [this, openPage](bool isLoggedOut) {
            m_isLeaving = false;
            if (isLoggedOut) {
                m_session.connection.disconnectTunnel(tunnel::DisconnectSource::DeviceRevoked);
                // Whatever the user has opened in the meantime stays open.
                if (m_session.navigation.current().id == openPage)
                    openLogin();
            }
            update();
        });
}

void FrameController::doNoticeAction() {
    switch (m_notice.action) {
    case home::NoticeAction::Nothing:
        break;
    case home::NoticeAction::GoToLogin:
        leaveRemovedDevice();
        break;
    case home::NoticeAction::AddTime:
        m_session.navigation.openFromFrame(Route::Expired, account::addTimeRoutes);
        break;
    case home::NoticeAction::Unblock:
        m_session.connection.unblock();
        break;
    }
}

void FrameController::doNoticeSideAction() {
    switch (m_notice.sideAction) {
    case home::NoticeSideAction::Nothing:
        break;
    case home::NoticeSideAction::OpenLink:
        openNoticeLink();
        break;
    case home::NoticeSideAction::Troubleshoot:
        m_showsTroubleshooting = true;
        emit changed();
        break;
    case home::NoticeSideAction::Close:
        closeNotice();
        break;
    }
}

void FrameController::openNoticeLink() {
    const auto link = m_notice.link;
    if (link.closes)
        closeNotice();
    if (link.route)
        m_session.navigation.push(*link.route);
    else if (link.withLogin)
        m_session.links.openWithLogin(QUrl(link.url));
    else if (!link.url.isEmpty())
        m_session.links.open(QUrl(link.url));
}

void FrameController::closeNotice() {
    switch (m_notice.closing) {
    case home::NoticeClosing::Nothing:
        break;
    case home::NoticeClosing::NewDevice:
        m_session.account.setNewDevice(false);
        break;
    case home::NoticeClosing::NewVersion:
        m_session.versions.markChangesSeen();
        break;
    case home::NoticeClosing::Update:
        m_session.versions.dismissUpdate();
        break;
    }
}

void FrameController::closeTroubleshooting() {
    m_showsTroubleshooting = false;
    emit changed();
}

void FrameController::sendProblemReport() {
    closeTroubleshooting();
    m_session.navigation.push(Route::ProblemReport, {}, PageTransition::Show);
}

} // namespace krtek::app
