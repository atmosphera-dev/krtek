// SPDX-License-Identifier: GPL-3.0-or-later
// "Select location" as one list of rows, so that only the ones on the screen have to be made.
#pragma once

#include "locations/open-places.h"

namespace krtek::locations {

struct LocationRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(krtek::locations::RowKind kind MEMBER kind)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(QString detail MEMBER detail)
    Q_PROPERTY(int gapAbove MEMBER gapAbove)
    Q_PROPERTY(int level MEMBER level)
    Q_PROPERTY(bool canAdd MEMBER canAdd)
    Q_PROPERTY(bool isFirst MEMBER isFirst)
    Q_PROPERTY(bool isLast MEMBER isLast)
    Q_PROPERTY(bool isChosen MEMBER isChosen)
    Q_PROPERTY(bool isUsable MEMBER isUsable)
    Q_PROPERTY(bool isBusy MEMBER isBusy)
    Q_PROPERTY(bool unfolds MEMBER unfolds)
    Q_PROPERTY(bool canUnfold MEMBER canUnfold)
    Q_PROPERTY(bool isOpen MEMBER isOpen)
    Q_PROPERTY(krtek::locations::RowMenu menu MEMBER menu)
    Q_PROPERTY(bool isMoving MEMBER isMoving)
    Q_PROPERTY(double shownPart MEMBER shownPart)
    Q_PROPERTY(QString chooseName MEMBER chooseName)
    Q_PROPERTY(QString menuName MEMBER menuName)
    Q_PROPERTY(QString unfoldName MEMBER unfoldName)

public:
    QString key{};
    RowKind kind = RowKind::Place;
    QString text{};
    // Under the name of a place, at the right end of a title, or the second line about a search.
    QString detail{};
    int gapAbove = 0;
    // How far inside of something else it is.
    int level = 0;
    bool canAdd = false; // a title with a button for a new list
    // Of the rows that belong together.
    bool isFirst = true;
    bool isLast = true;
    bool isChosen = false;
    bool isUsable = true;
    bool isBusy = false; // it is about to go
    // Whether it has a button to unfold it, and whether that does anything.
    bool unfolds = false;
    bool canUnfold = false;
    bool isOpen = false;
    RowMenu menu = RowMenu::NoMenu;
    // While what it is in unfolds or folds, and how much of its height is there.
    bool isMoving = false;
    double shownPart = 1;
    // For screen readers.
    QString chooseName{};
    QString menuName{};
    QString unfoldName{};

    bool operator==(const LocationRow &) const = default;
};

// What a row stands for.
struct RowTarget {
    Place place{};
    QString list{}; // the list that it is in
};

struct LocationRows {
    QList<LocationRow> rows{};
    QHash<QString, RowTarget> targets{};
    // The one to see when the page opens, or -1.
    int chosen = -1;
};

struct Listing {
    QString search{};
    std::optional<QList<Place>> recents{}; // missing: switched off
    QList<Place> lists{};
    QList<Place> countries{};
    // How many servers there are without a search and filters.
    int allServers = 0;
    // The keys of rows, and the ids of lists, that are about to go.
    QSet<QString> busy{};
    bool canChoose = true;
};

LocationRows locationRows(const Listing &listing, const OpenPlaces &open, const Catalog &catalog);

} // namespace krtek::locations
