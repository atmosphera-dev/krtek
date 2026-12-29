// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/location-rows.h"

using namespace Qt::StringLiterals;

namespace krtek::locations {
namespace {

constexpr int smallGap = 4;
constexpr int sectionGap = 24;

// Between two rows. In something that is unfolded there is only a line.
int gapBetween(const LocationRow &above, const LocationRow &below) {
    if (below.kind == RowKind::Title)
        return above.kind == RowKind::Place ? smallGap + sectionGap : sectionGap;
    return below.kind == RowKind::Place && below.level > 0 ? 1 : smallGap;
}

class Rows {
public:
    Rows(const Listing &listing, const OpenPlaces &open, const Catalog &catalog)
        : m_listing(listing), m_open(open), m_catalog(catalog) {}

    void addRecents(const QList<Place> &recents);
    void addLists();
    void addCountries();
    void addNothingFound();
    LocationRows take() { return std::move(m_result); }

private:
    struct Where {
        QString section{};
        QString list{};
        int level = 0;
        RowMenu menu = RowMenu::PlaceMenu;
        bool isBusy = false; // what it is in
    };
    void add(LocationRow row);
    void addTitle(const QString &key, const QString &text, const QString &detail = {});
    void addNote(const QString &key, const QString &text, int level = 0);
    LocationRow placeRow(const Place &place, const Where &where) const;
    void addPlace(const Place &place, const Where &where);
    void addGroup(const Place &place, const Where &where);

    const Listing &m_listing;
    const OpenPlaces &m_open;
    const Catalog &m_catalog;
    LocationRows m_result;
};

void Rows::add(LocationRow row) {
    if (!m_result.rows.isEmpty())
        row.gapAbove = gapBetween(m_result.rows.last(), row);
    m_result.rows << row;
}

void Rows::addTitle(const QString &key, const QString &text, const QString &detail) {
    add({.key = key, .kind = RowKind::Title, .text = text, .detail = detail});
}

void Rows::addNote(const QString &key, const QString &text, int level) {
    add({.key = key, .kind = RowKind::Note, .text = text, .level = level});
}

LocationRow Rows::placeRow(const Place &place, const Where &where) const {
    const bool isList = !place.id.customList.isEmpty();
    const auto key = keyOf(where.section, place.id);
    const auto label = labelOf(place, m_catalog);
    const TextArguments location{{u"location"_s, label}};
    const bool isBusy = where.isBusy || m_listing.busy.contains(key) ||
                        (isList && m_listing.busy.contains(place.id.customList));
    const bool isUsable = m_listing.canChoose && !isBusy && place.off == Off::No;
    LocationRow row{.key = key,
                    .text = label,
                    .level = where.level,
                    .isChosen = place.isChosen,
                    .isUsable = isUsable,
                    .isBusy = isBusy,
                    .menu = where.menu};
    if (isList && place.places.isEmpty())
        row.detail = m_catalog.text(translatable("select-location-view", "Empty"));
    row.chooseName =
        m_catalog.text(translatable("accessibility", "Connect to %(location)s"), location);
    row.menuName =
        isList ? m_catalog.text(translatable("accessibility", "Open menu for %(listName)s"),
                                {{u"listName"_s, label}})
               : m_catalog.text(translatable("accessibility", "Open menu for %(locationName)s"),
                                {{u"locationName"_s, label}});
    return row;
}

void Rows::addPlace(const Place &place, const Where &where) {
    auto row = placeRow(place, where);
    const bool isList = !place.id.customList.isEmpty();
    row.isFirst = where.level == 0;
    row.unfolds = isList || !place.places.isEmpty();
    // Also a list where everything is off, so that the user can change it.
    row.canUnfold = !place.places.isEmpty() && !row.isBusy && (isList || place.off == Off::No);
    row.isOpen = !place.places.isEmpty() && m_open.isOpen(row.key);
    const TextArguments location{{u"location"_s, row.text}};
    row.unfoldName =
        row.isOpen
            ? m_catalog.text(translatable("accessibility", "Collapse %(location)s"), location)
            : m_catalog.text(translatable("accessibility", "Expand %(location)s"), location);
    row.isLast = false;
    if (place.isChosen && where.section == countrySection)
        m_result.chosen = int(m_result.rows.size());
    m_result.targets.insert(row.key, {.place = place, .list = where.list});
    add(row);
    if (!row.isOpen)
        return;
    auto inside = where;
    ++inside.level;
    inside.section = sectionInside(where.section, place.id);
    inside.isBusy = row.isBusy;
    if (isList) {
        inside.list = place.id.customList;
        inside.menu = RowMenu::PlaceInListMenu;
    } else if (!where.list.isEmpty()) {
        // Only what the user has put into the list can be taken out of it.
        inside.menu = RowMenu::NoMenu;
    }
    for (const auto &each : place.places)
        addPlace(each, inside);
}

void Rows::addGroup(const Place &place, const Where &where) {
    addPlace(place, where);
    m_result.rows.last().isLast = true;
}

void Rows::addRecents(const QList<Place> &recents) {
    addTitle(u"title/recents"_s, m_catalog.text(translatable("select-location-view", "Recents")));
    if (recents.isEmpty())
        addNote(u"note/recents"_s, m_catalog.text(translatable("select-location-view",
                                                               "No recent selection history")));
    for (const auto &place : recents) {
        const bool isList = !place.id.customList.isEmpty();
        auto row = placeRow(place, {.section = recentSection,
                                    .menu = isList ? RowMenu::ListMenu : RowMenu::PlaceMenu});
        if (!isList)
            row.detail = parentsText(place, m_listing.countries);
        m_result.targets.insert(row.key, {.place = place});
        add(row);
    }
}

void Rows::addLists() {
    addTitle(u"title/lists"_s,
             m_catalog.text(translatable("select-location-view", "Custom lists")));
    m_result.rows.last().canAdd = true;
    for (const auto &list : m_listing.lists)
        addGroup(list, {.section = listSection, .menu = RowMenu::ListMenu});
    if (m_listing.lists.isEmpty())
        addNote(u"note/lists"_s,
                m_catalog.text(translatable("select-location-view",
                                            "Add a custom list by clicking the “+” icon")));
    else
        addNote(u"note/lists"_s,
                m_catalog.text(translatable("select-location-view",
                                            "Click “...“ on a location to add it to a list")),
                1);
}

void Rows::addCountries() {
    const int servers = serverCount(m_listing.countries);
    const auto count =
        servers == m_listing.allServers
            ? QString()
            : m_catalog.text(
                  translatable("select-location-view",
                               "Showing %(visibleRelays)s of %(totalRelays)s"),
                  {{u"visibleRelays"_s, servers}, {u"totalRelays"_s, m_listing.allServers}});
    addTitle(u"title/all"_s, m_catalog.text(translatable("select-location-view", "All locations")),
             count);
    for (const auto &country : m_listing.countries)
        addGroup(country, {.section = countrySection});
}

void Rows::addNothingFound() {
    add({.key = u"nothing"_s,
         .kind = RowKind::NothingFound,
         .text = m_catalog.styled(translatable("", "No result for <b>%(searchTerm)s</b>."),
                                  {{u"searchTerm"_s, m_listing.search}}),
         .detail = m_catalog.text(translatable("", "Try a different search."))});
}

} // namespace

LocationRows locationRows(const Listing &listing, const OpenPlaces &open, const Catalog &catalog) {
    Rows rows(listing, open, catalog);
    const bool isSearch = !listing.search.isEmpty();
    if (listing.recents && !isSearch)
        rows.addRecents(*listing.recents);
    if (!isSearch || !listing.lists.isEmpty())
        rows.addLists();
    if (!isSearch || !listing.countries.isEmpty())
        rows.addCountries();
    if (isSearch && listing.lists.isEmpty() && listing.countries.isEmpty())
        rows.addNothingFound();
    return rows.take();
}

} // namespace krtek::locations
