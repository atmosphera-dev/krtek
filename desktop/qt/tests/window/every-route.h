// SPDX-License-Identifier: GPL-3.0-or-later
// All pages of the app, one after the other.
#pragma once

#include "app-for-tests.h"

QString nameOf(krtek::Route route);
QList<krtek::Route> allPages();

// What can be read in the window, and what a screen reader is told about it.
QStringList textsOf(AppForTests &app);
// Answers of the service are still on their way when a page opens.
QStringList settledTexts(AppForTests &app);

// Opens it from the main page. False if there is nothing to see on it in this state, so the app leaves it.
bool openPage(AppForTests &app, krtek::Route route);

// For the page with the apps, instead of what this computer has.
krtek::app::Apps::Options oneApp();
