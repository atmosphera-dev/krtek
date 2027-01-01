// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "autostart.h"

namespace krtek::app {

// A link to Krtek's desktop file in the folder from which every desktop starts programs. It is the one of
// the Electron app, so whoever has turned that on keeps it.
class AutostartFile : public Autostart {
    Q_OBJECT

public:
    using Autostart::Autostart;

    // Also false if the app that the link leads to is not installed any more.
    bool isOn() const override;
    void setOn(bool on) override;

private:
    static bool createLink(const QString &link);
};

} // namespace krtek::app
