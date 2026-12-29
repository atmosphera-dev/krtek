// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/add-time-page.h"
#include "account/voucher-page.h"
#include "copy-mark.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The page to buy time or to go on to a voucher. A new account begins here.
class AddTimeController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::account::AddTimePage state READ state NOTIFY changed)
    Q_PROPERTY(krtek::app::CopyMark *copyMark READ copyMark CONSTANT)
    Q_PROPERTY(bool isDisconnecting READ isDisconnecting NOTIFY changed)
    Q_PROPERTY(bool isOpening READ isOpening NOTIFY changed)
    // The way to turn off lockdown mode, which blocks the page of the web.
    Q_PROPERTY(bool asksAboutLockdown READ asksAboutLockdown NOTIFY changed)
    Q_PROPERTY(bool lockdownMode READ lockdownMode NOTIFY changed)

public:
    explicit AddTimeController(Session &session);

    const account::AddTimePage &state() const { return m_state; }
    CopyMark *copyMark() { return &m_copyMark; }
    bool isDisconnecting() const { return m_isDisconnecting; }
    bool isOpening() const { return m_isOpening; }
    bool asksAboutLockdown() const { return m_asksAboutLockdown; }
    bool lockdownMode() const { return m_session.service.settings().lockdownMode; }

    Q_INVOKABLE void copyNumber();
    Q_INVOKABLE void disconnectMullvad();
    Q_INVOKABLE void buy();
    Q_INVOKABLE void openVoucher();
    Q_INVOKABLE void setLockdownMode(bool on);
    Q_INVOKABLE void closeQuestion();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    account::AddTimePage m_state;
    CopyMark m_copyMark;
    bool m_isDisconnecting = false;
    bool m_isOpening = false;
    bool m_asksAboutLockdown = false;
};

class VoucherController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::account::VoucherPage state READ state NOTIFY changed)
    Q_PROPERTY(QString code READ code NOTIFY changed)

public:
    explicit VoucherController(Session &session);

    const account::VoucherPage &state() const { return m_state; }
    const QString &code() const { return m_input.typedCode; }

    Q_INVOKABLE void typeCode(const QString &code);
    Q_INVOKABLE void send();
    Q_INVOKABLE void cancel();

signals:
    void changed();

private:
    using Answer = Result<account::Voucher, account::VoucherError>;
    void update();
    void onAnswer(const Answer &answer);
    void onProblem(account::VoucherError problem);

    Session &m_session;
    account::VoucherInput m_input;
    account::VoucherPage m_state;
    // Since it was sent.
    QElapsedTimer m_sent;
    QTimer m_wait;
};

// After a voucher, and when somebody has added time elsewhere.
class TimeAddedController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(QString heading READ heading NOTIFY changed)
    Q_PROPERTY(QString text READ text NOTIFY changed)

public:
    TimeAddedController(Session &session, const PageEntry &entry);

    QString heading() const;
    QString text() const;

    Q_INVOKABLE void goOn();

signals:
    void changed();

private:
    Session &m_session;
    const std::optional<account::Voucher> m_voucher;
};

// The end of the way of a new account.
class SetupFinishedController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")

public:
    explicit SetupFinishedController(Session &session) : m_session(session) {}

    Q_INVOKABLE void openPrivacyGuide();
    Q_INVOKABLE void start();

private:
    Session &m_session;
};

} // namespace krtek::app
