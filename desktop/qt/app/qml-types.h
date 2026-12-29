// SPDX-License-Identifier: GPL-3.0-or-later
// The values of core that the controllers give to QML.
#pragma once

#include "account/account-page.h"
#include "account/add-time-page.h"
#include "account/delete-account.h"
#include "account/login-page.h"
#include "account/voucher-page.h"
#include "home/connection-details.h"
#include "home/frame.h"
#include "home/main-page.h"
#include "home/notice-content.h"
#include "navigation-rules.h"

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

} // namespace krtek::app
