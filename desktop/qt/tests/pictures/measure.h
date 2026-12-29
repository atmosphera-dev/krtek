// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QJsonObject>
#include <QQuickWindow>

// Every control, text and icon that the window shows, with its place and look. The names of the values are
// those of the pictures of the Electron app, so that a program can compare the two:
//   rect      of the control or the item, `textRect` of the letters in it
//   seen      null for what is scrolled away
//   opacity   if it is dimmed
QJsonObject measure(QQuickWindow &window);
