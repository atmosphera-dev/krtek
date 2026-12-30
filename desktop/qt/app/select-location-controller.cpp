// SPDX-License-Identifier: GPL-3.0-or-later
#include "select-location-controller.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

using locations::Hop;
using locations::Off;

SelectLocationController::SelectLocationController(Session &session, const PageEntry &entry)
    : m_session(session), m_pageId(entry.id), m_shownHop(session.locationChoice.hop()) {
    using Service = service::ServiceState;
    const auto update = &SelectLocationController::update;
    connect(&session.service, &Service::settingsChanged, this, update);
    connect(&session.service, &Service::relayListChanged, this, update);
    connect(&session.matchingServers, &MatchingServers::changed, this, update);
    connect(&session.catalog, &Catalog::languageChanged, this, update);
    connect(&session.locationChoice, &LocationChoice::hopChanged, this, update);
    session.matchingServers.neededBy(this);
    this->update();
}

int SelectLocationController::multihop() const {
    return canChange() ? int(settings::relayChoiceOf(stored().relay).multihop) : -1;
}

void SelectLocationController::update() {
    if (std::exchange(m_shownHop, hop()) != hop()) {
        onHopChanged();
        return;
    }
    refresh();
    // News are shown at once, and end the motion.
    m_motion.reset();
    m_rows.setRows(m_shown.rows);
    // The list has to have the row before it can scroll there.
    if (m_waitsForChosen && m_shown.chosen >= 0) {
        m_waitsForChosen = false;
        emit middleRequested(m_shown.chosen);
    }
}

void SelectLocationController::refresh() {
    const auto &catalog = m_session.catalog;
    const auto &settings = stored();
    const auto choice = settings::relayChoiceOf(settings.relay);
    const auto &answer = m_session.matchingServers.answerFor(hop());
    auto chosen = locations::chosenPlaces(hop(), choice);
    chosen.taken = locations::takenServers(answer);
    forgetGone();

    const auto countries = locations::countryPlaces(
        m_session.service.relayList(), locations::listedServers(answer, choice.multihop), chosen,
        catalog);
    const auto lists = locations::listPlaces(settings.customLists, countries, chosen);
    locations::Listing listing{.search = m_search,
                               .lists = lists,
                               .countries = countries,
                               .allServers = int(answer.matches.size() + answer.discards.size()),
                               .busy = m_busy,
                               .canChoose = canChange()};
    if (settings.recents)
        listing.recents = locations::recentPlaces(hop() == Hop::Entry ? settings.recents->entries
                                                                      : settings.recents->exits,
                                                  countries, lists);
    if (!m_search.isEmpty()) {
        listing.countries = locations::foundPlaces(countries, m_search);
        listing.lists = locations::foundPlaces(lists, m_search);
    }
    m_open.update(listing.countries, listing.lists, !m_search.isEmpty());
    m_shown = locations::locationRows(listing, m_open, catalog);
    m_chips.setRows(
        locations::filterChips(hop(), settings, m_session.service.relayList(), catalog));
    updateMenu();
    emit changed();
    emit dialogChanged();
}

int SelectLocationController::rowOf(const QString &key) const {
    const auto &rows = m_shown.rows;
    const auto row = std::ranges::find(rows, key, &locations::LocationRow::key);
    return row == rows.end() ? -1 : int(row - rows.begin());
}

void SelectLocationController::onHopChanged() {
    m_open.clear();
    // Scrolling until the list is where it belongs means nothing.
    const auto position = m_scroll;
    update();
    m_scroll = position;
    scrollToStart();
}

void SelectLocationController::showStart() {
    auto &left = m_session.locationChoice.leftAt;
    if (left.page == m_pageId)
        m_scroll.remember(hop(), left.position);
    left = {m_pageId, {}};
    m_isStarted = true;
    scrollToStart();
}

void SelectLocationController::scrollToStart() {
    const auto position = m_scroll.of(hop());
    m_waitsForChosen = !position && !hasRecents() &&
                       m_session.matchingServers.answerFor(hop()) == relays::Partitions();
    if (position)
        emit positionRequested(rowOf(position->row), position->hidden);
    else if (m_shown.chosen >= 0 && !hasRecents())
        emit middleRequested(m_shown.chosen);
    else
        emit positionRequested(-1, 0);
}

void SelectLocationController::rememberPosition(int row, qreal hidden) {
    // The list also scrolls while the page is being made.
    if (!m_isStarted)
        return;
    const locations::ListPosition position{
        row >= 0 && row < m_rows.rowCount() ? m_rows.rows().at(row).key : QString(), hidden};
    if (row >= 0)
        m_waitsForChosen = false;
    m_scroll.remember(hop(), position);
    m_session.locationChoice.leftAt = {m_pageId, position};
}

void SelectLocationController::showHop(int hop) {
    m_session.locationChoice.showHop(Hop(hop));
}

void SelectLocationController::search(const QString &text) {
    // One letter finds too much.
    const auto search = text.size() < 2 ? QString() : text.toLower();
    if (search == m_search)
        return;
    m_search = search;
    m_scroll.reset(hop());
    const auto position = m_scroll;
    update();
    m_scroll = position;
    scrollToStart();
}

void SelectLocationController::choose(const QString &key) {
    const auto target = m_shown.targets.constFind(key);
    if (target == m_shown.targets.constEnd())
        return;
    const auto place = target->place.id;
    const bool goesBack = hop() == Hop::Exit;
    m_session.locationChoice.choose(place);
    if (goesBack)
        m_session.navigation.popAll();
}

void SelectLocationController::unfold(const QString &key, bool isOpen) {
    const auto before = m_shown.rows;
    m_open.set(key, isOpen);
    refresh();
    const int row = rowOf(key);
    if (row < 0)
        return update();
    m_motion = {.key = key, .opens = isOpen, .rows = isOpen ? m_shown.rows : before};
    if (!isOpen && row < before.size() && before.at(row).key == key)
        m_motion->rows[row] = m_shown.rows.at(row);
    const double end = isOpen ? 1 : 0;
    setPart(1 - end);
    emit motionRequested(1 - end, end);
}

void SelectLocationController::setPart(double part) {
    m_part = part;
    emit partChanged();
    if (!m_motion)
        return;
    const auto [key, opens, rows] = *m_motion;
    const bool isOver = part == (opens ? 1 : 0);
    if (isOver)
        m_motion.reset();
    m_rows.setRows(isOver ? m_shown.rows : locations::partlyUnfolded(rows, key, part));
    // The list follows what comes, as far as the place itself stays in sight.
    const auto [first, count] = locations::rowsInside(m_rows.rows(), key);
    if (opens && count > 0)
        emit rowsUnfolded(int(first - 1), int(first + count - 1));
}

void SelectLocationController::removeFilter(const QString &key) {
    m_session.locationChoice.removeFilter(key);
    m_scroll.reset(hop());
    scrollToStart();
}

void SelectLocationController::switchRecents() {
    if (!hasRecents()) {
        m_session.mullvadSettings.setEnableRecents(true);
        return;
    }
    m_asksAboutRecents = true;
    emit dialogChanged();
}

void SelectLocationController::keepRecents() {
    m_asksAboutRecents = false;
    emit dialogChanged();
}

void SelectLocationController::disableRecents() {
    m_session.mullvadSettings.setEnableRecents(false);
    keepRecents();
}

void SelectLocationController::openMenu(const QString &key) {
    m_menuKey = key;
    m_menuTarget = m_shown.targets.value(key);
    updateMenu();
}

void SelectLocationController::updateMenu() {
    // The place can have changed while its menu is open.
    if (const auto target = m_shown.targets.constFind(m_menuKey);
        target != m_shown.targets.constEnd())
        m_menuTarget = *target;
    const auto &catalog = m_session.catalog;
    const auto label = locations::labelOf(m_menuTarget.place, catalog);
    QList<ListEntry> entries;
    for (const auto &list : stored().customLists) {
        const bool isIn = list.locations.contains(m_menuTarget.place.id);
        entries.append(
            {.key = list.id,
             .text =
                 isIn ? catalog.text(translatable("custom-list-feature", "%(customList)s (Added)"),
                                     {{u"customList"_s, list.name}})
                      : list.name,
             .name = catalog.text(translatable("accessibility", "Add %(location)s to %(listName)s"),
                                  {{u"location"_s, label}, {u"listName"_s, list.name}}),
             .isUsable = !isIn});
    }
    m_menuLists.setRows(entries);
    emit menuChanged();
}

QString SelectLocationController::menuTitle() const {
    return m_session.catalog.text(
        translatable("custom-list-feature", "Add %(locationName)s to list"),
        {{u"locationName"_s, locations::labelOf(m_menuTarget.place, m_session.catalog)}});
}

QString SelectLocationController::newListName() const {
    return m_session.catalog.text(
        translatable("custom-list-feature", "Add %(locationName)s to new list"),
        {{u"locationName"_s, locations::labelOf(m_menuTarget.place, m_session.catalog)}});
}

bool SelectLocationController::canMoveTo(Hop target) const {
    const auto &place = m_menuTarget.place;
    return hasEntry() && canChange() && hop() != target && place.off == Off::No &&
           locations::canMoveTo(target, place.id, settings::relayChoiceOf(stored().relay),
                                m_session.service.relayList(),
                                m_session.matchingServers.answerFor(target));
}

void SelectLocationController::move(Hop hop) {
    m_session.locationChoice.moveTo(hop, m_menuTarget.place.id);
}

void SelectLocationController::addToList(const QString &list) {
    m_session.mullvadSettings.changeList(list, [place = m_menuTarget.place.id](const auto &newest) {
        return locations::withPlaceAdded(newest, place);
    });
}

void SelectLocationController::markBusy(const QString &what, bool isBusy) {
    if (isBusy)
        m_busy << what;
    else
        m_busy.remove(what);
    update();
}

// What comes back later is not about to go.
void SelectLocationController::forgetGone() {
    m_busy.removeIf([this](const QString &what) {
        for (const auto &list : stored().customLists) {
            if (list.id == what)
                return false;
            for (const auto &place : list.locations) {
                if (locations::keyOf(list.id, place) == what)
                    return false;
            }
        }
        return true;
    });
}

void SelectLocationController::removeFromList() {
    const auto place = m_menuTarget.place.id;
    const auto list = m_menuTarget.list;
    const auto key = locations::keyOf(list, place);
    markBusy(key, true);
    m_session.mullvadSettings
        .changeList(
            list,
            [place](const auto &newest) { return locations::withPlaceRemoved(newest, place); })
        .then(this, [this, key](const MullvadSettings::NameProblem &problem) {
            if (problem)
                markBusy(key, false);
        });
}

void SelectLocationController::askToDelete() {
    m_deletionQuestion = m_session.catalog.text(
        translatable("custom-list-feature", "Do you want to delete the list %(list)s?"),
        {{u"list"_s, m_menuTarget.place.name}});
    m_asksToDelete = true;
    emit dialogChanged();
}

void SelectLocationController::keepList() {
    m_asksToDelete = false;
    emit dialogChanged();
}

void SelectLocationController::deleteList() {
    const auto list = m_menuTarget.place.id.customList;
    keepList();
    markBusy(list, true);
    m_session.mullvadSettings.deleteList(list).then(this, [this, list](bool worked) {
        if (!worked)
            markBusy(list, false);
    });
}

void SelectLocationController::newList(bool withPlace) {
    ++m_dialog;
    m_newPlaces = withPlace ? QList{m_menuTarget.place.id} : QList<relays::LocationId>();
    m_name.start({});
    m_isSavingName = false;
    m_namesList = true;
    emit dialogChanged();
}

void SelectLocationController::editName() {
    ++m_dialog;
    m_namedList = m_menuTarget.place.id.customList;
    m_name.start(m_menuTarget.place.name);
    m_isSavingName = false;
    m_namesList = true;
    emit dialogChanged();
}

void SelectLocationController::typeName(const QString &text) {
    m_name.type(text);
    emit dialogChanged();
}

void SelectLocationController::saveName() {
    if (!canSaveName())
        return;
    m_isSavingName = true;
    emit dialogChanged();
    const auto name = m_name.name();
    auto &settings = m_session.mullvadSettings;
    const auto saved = m_name.isNew()
                           ? settings.createList({.name = name, .locations = m_newPlaces})
                           : settings.changeList(m_namedList, [name](relays::CustomList newest) {
                                 newest.name = name;
                                 return newest;
                             });
    QFuture<MullvadSettings::NameProblem>(saved).then(
        this, [this, dialog = m_dialog](const MullvadSettings::NameProblem &problem) {
            if (dialog != m_dialog)
                return;
            m_isSavingName = false;
            if (problem == settings::NameError::AlreadyExists)
                m_name.refuse();
            else if (problem)
                m_name.fail();
            else
                m_namesList = false;
            emit dialogChanged();
        });
}

void SelectLocationController::cancelName() {
    ++m_dialog;
    m_isSavingName = false;
    m_namesList = false;
    emit dialogChanged();
}

} // namespace krtek::app
