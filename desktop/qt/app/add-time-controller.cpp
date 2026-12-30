// SPDX-License-Identifier: GPL-3.0-or-later
#include "add-time-controller.h"

#include "account/account-texts.h"
#include "home/app-notices.h"

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

const QString privacyGuide = u"https://mullvad.net/help/first-steps-towards-online-privacy/"_s;

const QString voucherArgument = u"voucher"_s;

std::optional<account::Voucher> voucherOf(const PageEntry &entry) {
    const QVariant voucher = entry.arguments.value(voucherArgument);
    return voucher.isValid() ? std::optional(voucher.value<account::Voucher>()) : std::nullopt;
}

void leaveSetup(Session &session) {
    session.account.finishSetup();
    session.navigation.reset(Route::Main, PageTransition::Push);
}

} // namespace

AddTimeController::AddTimeController(Session &session) : m_session(session) {
    connect(&session.account, &Account::changed, this, &AddTimeController::update);
    connect(&session.connection, &Connection::changed, this, &AddTimeController::update);
    connect(&session.service, &service::ServiceState::settingsChanged, this,
            &AddTimeController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &AddTimeController::update);
    update();
}

void AddTimeController::update() {
    const auto &account = m_session.account;
    // While the page of an account that is gone leaves, it still shows it.
    if (account.isLoggedIn())
        m_state = account::addTimePage(
            {.login = account.login(),
             .time = account.timeState(),
             .accountNumber = account.number(),
             .deviceName = account.deviceName(),
             .isBlocked = account::isInternetBlocked(m_session.connection.state()),
             .lockdownMode = lockdownMode()},
            m_session.catalog);
    emit changed();
}

void AddTimeController::copyNumber() {
    m_copyMark.copy(m_session.account.number());
}

void AddTimeController::disconnectMullvad() {
    m_isDisconnecting = true;
    emit changed();
    m_session.connection.disconnectTunnel(tunnel::DisconnectSource::ExpiredAccount)
        .then(this, [this](bool) {
            m_isDisconnecting = false;
            emit changed();
        });
}

void AddTimeController::buy() {
    if (m_state.isLockedDown) {
        m_asksAboutLockdown = true;
        emit changed();
        return;
    }
    m_isOpening = true;
    emit changed();
    m_session.links.openWithLogin(QUrl(home::purchasePage)).then(this, [this] {
        m_isOpening = false;
        emit changed();
    });
}

void AddTimeController::openVoucher() {
    m_session.navigation.push(Route::RedeemVoucher);
}

void AddTimeController::setLockdownMode(bool on) {
    m_session.connection.setLockdownMode(on);
}

void AddTimeController::closeQuestion() {
    m_asksAboutLockdown = false;
    emit changed();
}

VoucherController::VoucherController(Session &session) : m_session(session) {
    m_wait.setSingleShot(true);
    connect(&session.catalog, &Catalog::languageChanged, this, &VoucherController::update);
    update();
}

void VoucherController::update() {
    m_state = account::voucherPage(m_input, m_session.catalog);
    emit changed();
}

void VoucherController::typeCode(const QString &code) {
    m_input.typedCode = code;
    update();
}

void VoucherController::send() {
    if (!m_state.canSend)
        return;
    m_input.sentCode = m_input.typedCode;
    m_input.isSending = true;
    m_sent.start();
    update();
    m_session.account.redeem(m_input.sentCode).then(this, [this](const Answer &answer) {
        onAnswer(answer);
    });
}

void VoucherController::onAnswer(const Answer &answer) {
    if (!answer) {
        // So that everybody sees that it was sent once more.
        const auto left = m_session.options.leastVoucherTime - m_sent.durationElapsed();
        m_wait.disconnect(this);
        connect(&m_wait, &QTimer::timeout, this,
                [this, problem = answer.error()] { onProblem(problem); });
        m_wait.start(std::max(std::chrono::duration_cast<std::chrono::milliseconds>(left),
                              std::chrono::milliseconds(0)));
        return;
    }
    // The user may have left the page.
    auto &navigation = m_session.navigation;
    const bool isOpen = navigation.current().route == Route::RedeemVoucher;
    const QVariantMap arguments{{voucherArgument, QVariant::fromValue(answer.value())}};
    if (isOpen && m_session.account.timeState() == account::TimeState::Over)
        navigation.resetAbove(Route::TimeAdded, Route::VoucherSuccess, arguments);
    else if (isOpen)
        navigation.push(Route::VoucherSuccess, arguments);
    m_session.account.takeVoucher(answer.value());
}

void VoucherController::onProblem(account::VoucherError problem) {
    m_input.isSending = false;
    m_input.problem = problem;
    update();
}

void VoucherController::cancel() {
    m_session.navigation.popOrMain();
}

TimeAddedController::TimeAddedController(Session &session, const PageEntry &entry)
    : m_session(session), m_voucher(voucherOf(entry)) {
    connect(&session.account, &Account::changed, this, &TimeAddedController::changed);
    connect(&session.catalog, &Catalog::languageChanged, this, &TimeAddedController::changed);
}

QString TimeAddedController::heading() const {
    return m_session.catalog.text(
        m_voucher ? translatable("connect-view", "Voucher was successfully redeemed")
                  : translatable("connect-view", "Time was successfully added"));
}

QString TimeAddedController::text() const {
    if (m_voucher)
        return account::timeAddedText(m_voucher->newExpiry, m_voucher->secondsAdded,
                                      m_session.catalog);
    return account::timeAddedText(m_session.account.expiry(), {}, m_session.catalog);
}

void TimeAddedController::goOn() {
    if (m_session.account.login().isNewAccount())
        m_session.navigation.push(Route::SetupFinished);
    else
        leaveSetup(m_session);
}

void SetupFinishedController::openPrivacyGuide() {
    m_session.links.open(QUrl(privacyGuide));
}

void SetupFinishedController::start() {
    leaveSetup(m_session);
}

} // namespace krtek::app
