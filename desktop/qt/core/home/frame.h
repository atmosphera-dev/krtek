// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "home/home-state.h"

#include <QDateTime>

namespace krtek::home {

// The upper part of the left column, which is there on every page.
struct Hero {
    Q_GADGET
    Q_PROPERTY(QString headline MEMBER headline)
    Q_PROPERTY(krtek::home::Tone tone MEMBER tone)
    Q_PROPERTY(bool isLong MEMBER isLong)
    Q_PROPERTY(QString line MEMBER line)
    Q_PROPERTY(krtek::mascot::Picture established MEMBER established)
    Q_PROPERTY(krtek::mascot::Picture destination MEMBER destination)

public:
    // Empty until the service has answered.
    QString headline{};
    Tone tone = Tone::Negative;
    // Then it gets a smaller font, so that it fits.
    bool isLong = false;
    QString line{};
    mascot::Picture established = mascot::Picture::Disconnected;
    mascot::Picture destination = mascot::Picture::Disconnected;

    bool operator==(const Hero &) const = default;
};

// The mole that shows both connections, in the window, on its icon and in the tray. The plain one while nothing is known.
mascot::State moleOf(const HomeState &state);
// The picture that it has when nothing is connecting. Nothing meanwhile.
std::optional<mascot::Picture> reachedPicture(const HomeState &state);

Hero hero(const HomeState &state, const std::optional<tunnel::Location> &place,
          const Catalog &catalog);

// The account at the bottom of the left column.
struct AccountPill {
    Q_GADGET
    Q_PROPERTY(bool enabled MEMBER enabled)
    Q_PROPERTY(bool showsLogIn MEMBER showsLogIn)
    Q_PROPERTY(QString deviceName MEMBER deviceName)
    Q_PROPERTY(QString timeLeft MEMBER timeLeft)
    Q_PROPERTY(bool outOfTime MEMBER outOfTime)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString description MEMBER description)

public:
    bool enabled = false;
    bool showsLogIn = true;
    QString deviceName{};
    // Empty as long as nobody knows it.
    QString timeLeft{};
    bool outOfTime = false;
    // For screen readers.
    QString name{};
    QString description{};

    bool operator==(const AccountPill &) const = default;
};

struct AccountInput {
    bool hasService = false;
    Access access = Access::LoggedOut;
    QString deviceName{};
    std::optional<QDateTime> expiry{};
    QDateTime now{};
};

AccountPill accountPill(const AccountInput &input, const Catalog &catalog);

} // namespace krtek::home
