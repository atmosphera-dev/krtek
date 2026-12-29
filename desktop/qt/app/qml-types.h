// SPDX-License-Identifier: GPL-3.0-or-later
// The values of core that the controllers give to QML.
#pragma once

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
