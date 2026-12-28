// SPDX-License-Identifier: GPL-3.0-or-later
// The words in which the frame of the window and the main page speak about the two connections. They are
// in one file because a namespace can describe itself to QML only once.
#pragma once

#include <QObject>

namespace krtek::home {
Q_NAMESPACE

enum class Status {
    Connected,
    Connecting,
    Disconnected,
    Disconnecting,
    Blocking,
    Blocked,
    Error,
    WaitingForMullvad,
    WaitingForNetwork,
    Paused,
    Unprotected,
};
Q_ENUM_NS(Status)

// Which connections the headline is about.
enum class Names { Nothing, Mullvad, WireGuard, Both };
Q_ENUM_NS(Names)

// What happens to all other traffic while only WireGuard is connected.
enum class TrafficNote { Nothing, Direct, Lockdown };
Q_ENUM_NS(TrafficNote)

// How a status is colored. Theme.toneColors has the colors in this order.
enum class Tone { Positive, Neutral, Muted, Paused, Negative };
Q_ENUM_NS(Tone)

// What the Mullvad account allows right now. It only decides what the Mullvad part of the app shows.
// It never decides which page the app opens on, and never affects WireGuard.
enum class Access { LoggedOut, DeviceRemoved, OutOfTime, Ready };
Q_ENUM_NS(Access)

// Box: with a border and a title. Plain: only a text in the middle.
enum class NoticeShape { Nothing, Box, Plain };
Q_ENUM_NS(NoticeShape)

// The sign in front of the title.
enum class NoticeSign { Block, Good, Warning, Bad };
Q_ENUM_NS(NoticeSign)

// What the button under the text does.
enum class NoticeAction { Nothing, GoToLogin, AddTime, Unblock };
Q_ENUM_NS(NoticeAction)

// What the icon next to the text does.
enum class NoticeSideAction { Nothing, OpenLink, Troubleshoot, Close };
Q_ENUM_NS(NoticeSideAction)

} // namespace krtek::home
