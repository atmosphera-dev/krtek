// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "mascot.h"
#include "tray-types.h"

#include <QHash>
#include <QIcon>
#include <QImage>

namespace krtek::app {

// What the icon in the tray looks like, in every size that there is. The panel takes the one that fits.
class TrayPictures {
public:
    // Before anything is known.
    static TrayImages placeholder();
    // The mole of the window, also on the way from one picture to another.
    TrayImages mole(const mascot::Wipe &wipe, bool hasDot);
    // Without colors there is only the mole with a lock, see desktop::lockFrame().
    static TrayImages lock(int frame, bool hasDot);
    // The mole at rest, for the window. The desktop takes the size that fits here too.
    QIcon icon(mascot::Picture picture);

private:
    const QList<QImage> &sizesOf(mascot::Picture picture);

    QHash<mascot::Picture, QList<QImage>> m_read;
};

} // namespace krtek::app
