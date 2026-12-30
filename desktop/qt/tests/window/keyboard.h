// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "app-for-tests.h"

// The kind and the name of an item, for messages.
QString describe(QQuickItem *item);
QRectF sceneRect(const QQuickItem *item);

// Whether the page that is open has something to click or to type in, for a screen reader.
bool hasControls(AppForTests &app);

// Goes through the page with Tab until the focus leaves it. What has the focus has to be on the screen and show it.
QStringList keyboardProblems(AppForTests &app, qsizetype &reached);
