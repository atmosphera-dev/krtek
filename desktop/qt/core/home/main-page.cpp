// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/main-page.h"

#include "home/active-features.h"
#include "home/connection-details.h"
#include "home/home-texts.h"
#include "home/mullvad-rows.h"
#include "private-networks/tunnel-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::home {
namespace {

// Where Mullvad goes while it is on, and otherwise where the user wants it to go.
void addLocation(MainPage &page, const MainPageInput &input, const Catalog &catalog) {
    const QString live = page.isLive ? internetLocation(input.place, catalog) : QString();
    const QString selected = selectedLocationName(input.settings, input.countries, catalog);
    page.locationTitle =
        live.isEmpty() ? catalog.text(translatable("home-view", "Location")) : live;
    if (live.isEmpty())
        page.locationValue = selected;
    else
        page.locationSubtitle =
            hostnameText(input.place->hostname, input.place->entryHostname, catalog);
    page.locationName = catalog.text(
        translatable("accessibility", "Select location. Current location is %(location)s"),
        {{u"location"_s, live.isEmpty() ? selected : live}});
    page.canOpenLocation = canOpenLocationRow(input.state.access);
}

void addWireGuard(MainPage &page, const MainPageInput &input, const Catalog &catalog) {
    const auto text = wireGuardRowText(
        input.state.wireGuard, networks::pausedText(input.wireGuardStatus, catalog), catalog);
    page.wireGuardStatus = text.text;
    page.wireGuardTone = text.tone;
    page.canSwitchWireGuard = input.canSwitchWireGuard;
    if (input.wireGuard) {
        page.hasTunnel = true;
        page.wireGuardOn = input.wireGuard->enabled;
        page.routedRanges = input.wireGuard->routedRanges.join(u", ");
    }
}

} // namespace

MainPage mainPage(const MainPageInput &input, const Catalog &catalog) {
    const auto &state = input.state;
    const auto text = mullvadRowText(shownMullvadStatus(state), state.access, catalog);
    const auto mullvad = mullvadSwitch(state.mullvad, state.access);
    MainPage page{.mullvadStatus = text.text,
                  .mullvadTone = text.tone,
                  .mullvadOn = mullvad.on,
                  .canSwitchMullvad = mullvad.action != SwitchAction::Nothing,
                  .showsLogIn = showsLogIn(state.access),
                  .isLive = hasLiveConnection(state.mullvad)};
    addLocation(page, input, catalog);
    if (page.isLive)
        page.features = featureNames(input.tunnel.features, catalog);
    addWireGuard(page, input, catalog);
    return page;
}

} // namespace krtek::home
