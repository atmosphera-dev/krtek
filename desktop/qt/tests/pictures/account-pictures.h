// SPDX-License-Identifier: GPL-3.0-or-later
// The pages of the account in all their states. The names are those of the pictures of the Electron app.
#pragma once

#include "app-for-tests.h"

struct AccountPicture {
    QString name;
    QString scene;
    // The way there, as a user goes it, and what the service does meanwhile.
    std::function<void(AppForTests &)> steps;
};

const QList<AccountPicture> &accountPictures();
