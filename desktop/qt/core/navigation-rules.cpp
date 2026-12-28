// SPDX-License-Identifier: GPL-3.0-or-later
#include "navigation-rules.h"

namespace krtek {

PageTransition oppositeTransition(PageTransition transition) {
    switch (transition) {
    case PageTransition::Show:
        return PageTransition::Dismiss;
    case PageTransition::Push:
        return PageTransition::Pop;
    case PageTransition::Dismiss:
    case PageTransition::Pop:
    case PageTransition::None:
        return PageTransition::None;
    }
    Q_UNREACHABLE_RETURN(PageTransition::None);
}

Route navigationBase(bool connectedToDaemon) {
    return connectedToDaemon ? Route::Main : Route::Launch;
}

std::optional<Route> baseToOpen(Route previousBase, Route base, bool keepingPage) {
    if (base == previousBase || (keepingPage && base == Route::Launch))
        return std::nullopt;
    return base;
}

PageTransition stateTransition(Route from, Route to) {
    switch (to) {
    case Route::Launch:
        return from == Route::Login || from == Route::Main ? PageTransition::Pop
                                                           : PageTransition::Dismiss;
    case Route::Login:
        if (from == Route::Launch)
            return PageTransition::Push;
        return from == Route::Main || from == Route::TooManyDevices ? PageTransition::Pop
                                                                    : PageTransition::Dismiss;
    case Route::Main:
        return from == Route::Launch ? PageTransition::Push : PageTransition::Pop;
    case Route::Expired:
        return from == Route::Launch || from == Route::Login || from == Route::TooManyDevices
                   ? PageTransition::Push
                   : PageTransition::Dismiss;
    case Route::TimeAdded:
        return from == Route::Expired || from == Route::RedeemVoucher ? PageTransition::Push
                                                                      : PageTransition::Dismiss;
    case Route::TooManyDevices:
        return from == Route::Login ? PageTransition::Push : PageTransition::None;
    default:
        return PageTransition::None;
    }
}

bool hasBackButton(Route route) {
    return route != Route::Main && route != Route::Launch;
}

bool isBackKey(int key, Qt::KeyboardModifiers modifiers, bool isComposing, bool isUsed,
               bool dialogOpen) {
    if (key == Qt::Key_Escape)
        return !dialogOpen && !isComposing && !isUsed;
    return modifiers.testFlag(Qt::AltModifier) &&
           (key == Qt::Key_BracketLeft || key == Qt::Key_Left);
}

} // namespace krtek
