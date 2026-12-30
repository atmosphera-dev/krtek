// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "parent-window.h"

// A window with a name for the portals, and who has it at the moment.
struct WindowForTests {
    const QString name = QStringLiteral("wayland:the window of the app");
    int claims = 0;
    // Says the name only with `tell()`.
    bool isLate = false;

    krtek::app::ClaimWindow claimWindow() {
        return [this](const krtek::app::WindowNamed &named) {
            m_named = named;
            if (!isLate)
                tell();
            return std::make_unique<Claim>(claims);
        };
    }
    void tell() const { m_named(name); }

private:
    struct Claim : krtek::app::WindowClaim {
        explicit Claim(int &claims) : m_claims(claims) { ++m_claims; }
        ~Claim() override { --m_claims; }
        Q_DISABLE_COPY_MOVE(Claim)
        int &m_claims;
    };
    krtek::app::WindowNamed m_named;
};
