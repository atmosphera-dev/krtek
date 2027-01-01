// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "apps-for-tests.h"
#include "page-picture.h"

// The pages about other programs: split tunneling, the problem report, and a newer version. `apps` are what
// this computer has, for as long as the pictures are taken.
QList<PagePicture> desktopPictures(const AppsForTests &apps);
