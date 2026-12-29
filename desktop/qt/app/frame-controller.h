// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home/app-notices.h"
#include "home/frame.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The left column and what lies over the whole window. It is the same on every page.
class FrameController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::home::Hero hero READ hero NOTIFY changed)
    Q_PROPERTY(krtek::home::NoticeContent notice READ notice NOTIFY changed)
    Q_PROPERTY(krtek::home::AccountPill account READ account NOTIFY changed)
    Q_PROPERTY(bool hasUpdate READ hasUpdate NOTIFY changed)
    Q_PROPERTY(bool showsBack READ showsBack NOTIFY pageChanged)
    // Whether these dialogs are open.
    Q_PROPERTY(bool asksToUnblock READ asksToUnblock NOTIFY changed)
    Q_PROPERTY(bool showsTroubleshooting READ showsTroubleshooting NOTIFY changed)

public:
    explicit FrameController(Session &session, QObject *parent = nullptr);

    const home::Hero &hero() const { return m_hero; }
    const home::NoticeContent &notice() const { return m_notice; }
    const home::AccountPill &account() const { return m_account; }
    bool hasUpdate() const { return m_hasUpdate; }
    bool showsBack() const;
    bool asksToUnblock() const { return m_asksToUnblock; }
    bool showsTroubleshooting() const { return m_showsTroubleshooting; }

    Q_INVOKABLE void goBack();
    // For a key that nothing else has used. True if it was the one for Back.
    Q_INVOKABLE bool pressKey(int key, int modifiers);
    Q_INVOKABLE void openSettings();
    Q_INVOKABLE void openAccount();

    // The button of the notice, the icon next to its text, and the link in it.
    Q_INVOKABLE void doNoticeAction();
    Q_INVOKABLE void doNoticeSideAction();
    Q_INVOKABLE void openNoticeLink();

    // The answers to "Going to login will unblock the Internet".
    Q_INVOKABLE void unblockAndLogIn();
    Q_INVOKABLE void stayBlocked();

    Q_INVOKABLE void closeTroubleshooting();
    Q_INVOKABLE void sendProblemReport();

signals:
    void changed();
    void pageChanged();

private:
    void update();
    home::AppNoticeInput appNoticeInput() const;
    void openLogin();
    void leaveRemovedDevice();
    void closeNotice();

    Session &m_session;
    home::Hero m_hero;
    home::NoticeContent m_notice;
    home::AccountPill m_account;
    bool m_hasUpdate = false;
    bool m_asksToUnblock = false;
    bool m_showsTroubleshooting = false;
    // The session of a removed device is ended only once.
    bool m_isLeaving = false;
};

} // namespace krtek::app
