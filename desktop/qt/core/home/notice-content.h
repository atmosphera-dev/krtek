// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home/enums.h"
#include "navigation-rules.h"

#include <QStringList>

#include <optional>

namespace krtek::home {

// What closing a notice remembers.
enum class NoticeClosing { Nothing, NewDevice, NewVersion, Update };

// A page of the app, or a page of the web.
struct NoticeLink {
    std::optional<Route> route{};
    QString url{};
    // Mullvad's page then knows the account.
    bool withLogin = false;
    // The notice is done once its link has been opened.
    bool closes = false;

    bool operator==(const NoticeLink &) const = default;
};

struct Troubleshooting {
    Q_GADGET
    Q_PROPERTY(QString details MEMBER details)
    Q_PROPERTY(QStringList steps MEMBER steps)

public:
    QString details{};
    QStringList steps{};

    bool operator==(const Troubleshooting &) const = default;
};

struct NoticeContent {
    Q_GADGET
    Q_PROPERTY(krtek::home::NoticeShape shape MEMBER shape)
    Q_PROPERTY(krtek::home::NoticeSign sign MEMBER sign)
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(int titleLines MEMBER titleLines)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(bool marked MEMBER marked)
    Q_PROPERTY(int textLines MEMBER textLines)
    Q_PROPERTY(QString linkName MEMBER linkName)
    Q_PROPERTY(bool inProgress MEMBER inProgress)
    Q_PROPERTY(krtek::home::NoticeAction action MEMBER action)
    Q_PROPERTY(QString actionText MEMBER actionText)
    Q_PROPERTY(bool actionEnabled MEMBER actionEnabled)
    Q_PROPERTY(krtek::home::NoticeSideAction sideAction MEMBER sideAction)
    Q_PROPERTY(QString sideActionText MEMBER sideActionText)
    Q_PROPERTY(krtek::home::Troubleshooting troubleshooting MEMBER troubleshooting)

public:
    NoticeShape shape = NoticeShape::Nothing;
    NoticeSign sign = NoticeSign::Block;
    QString title{};
    int titleLines = 1;
    QString text{};
    // The text comes from Catalog::styled, with a link in it.
    bool marked = false;
    int textLines = 4;
    // For screen readers, if the link says too little about where it goes.
    QString linkName{};
    bool inProgress = false;
    NoticeAction action = NoticeAction::Nothing;
    QString actionText{};
    bool actionEnabled = true;
    NoticeSideAction sideAction = NoticeSideAction::Nothing;
    QString sideActionText{};
    Troubleshooting troubleshooting{};
    // Of the text, or of the icon next to it.
    NoticeLink link{};
    NoticeClosing closing = NoticeClosing::Nothing;

    bool operator==(const NoticeContent &) const = default;
};

} // namespace krtek::home
