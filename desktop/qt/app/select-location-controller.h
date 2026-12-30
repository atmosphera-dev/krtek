// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "locations/custom-lists.h"
#include "locations/location-rows.h"
#include "locations/server-filter.h"
#include "locations/unfolding.h"
#include "row-list.h"
#include "session.h"
#include "settings/settings-texts.h"

#include <qqmlregistration.h>

namespace krtek::app {

// A list in the menu of a place.
struct ListEntry {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(bool isUsable MEMBER isUsable)

public:
    QString key{}; // the id of the list
    QString text{};
    QString name{}; // for screen readers
    bool isUsable = true;

    bool operator==(const ListEntry &) const = default;
};

// "Select location".
class SelectLocationController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::RowList *rows READ rows CONSTANT)
    Q_PROPERTY(krtek::RowList *chips READ chips CONSTANT)
    Q_PROPERTY(bool hasRemovableFilter READ hasRemovableFilter NOTIFY changed)
    Q_PROPERTY(bool hasEntry READ hasEntry NOTIFY changed)
    Q_PROPERTY(krtek::locations::Hop hop READ hop NOTIFY changed)
    // The number of a `settings::Multihop`, or -1.
    Q_PROPERTY(int multihop READ multihop NOTIFY changed)
    Q_PROPERTY(bool canChange READ canChange NOTIFY changed)
    Q_PROPERTY(bool hasRecents READ hasRecents NOTIFY changed)

    // How far a place is open while it unfolds or folds. The page moves it.
    Q_PROPERTY(double part READ part WRITE setPart NOTIFY partChanged)

    // The menu of a place.
    Q_PROPERTY(QString menuTitle READ menuTitle NOTIFY menuChanged)
    Q_PROPERTY(QString newListName READ newListName NOTIFY menuChanged)
    Q_PROPERTY(bool canBeEntry READ canBeEntry NOTIFY menuChanged)
    Q_PROPERTY(bool canBeExit READ canBeExit NOTIFY menuChanged)
    Q_PROPERTY(krtek::RowList *menuLists READ menuLists CONSTANT)

    Q_PROPERTY(bool asksAboutRecents READ asksAboutRecents NOTIFY dialogChanged)
    Q_PROPERTY(bool asksToDelete READ asksToDelete NOTIFY dialogChanged)
    Q_PROPERTY(QString deletionQuestion READ deletionQuestion NOTIFY dialogChanged)
    // The name of a new list, or another one for a list.
    Q_PROPERTY(bool namesList READ namesList NOTIFY dialogChanged)
    Q_PROPERTY(bool isNewList READ isNewList NOTIFY dialogChanged)
    Q_PROPERTY(QString listName READ listName NOTIFY dialogChanged)
    Q_PROPERTY(bool isNameWrong READ isNameWrong NOTIFY dialogChanged)
    Q_PROPERTY(QString nameHint READ nameHint NOTIFY dialogChanged)
    Q_PROPERTY(bool canSaveName READ canSaveName NOTIFY dialogChanged)
    Q_PROPERTY(bool isSavingName READ isSavingName NOTIFY dialogChanged)
    Q_PROPERTY(int longestName READ longestName CONSTANT)

public:
    SelectLocationController(Session &session, const PageEntry &entry);

    RowList *rows() { return &m_rows; }
    RowList *chips() { return &m_chips; }
    // Those that can be removed come first.
    bool hasRemovableFilter() const {
        return !m_chips.rows().isEmpty() && m_chips.rows().first().canRemove;
    }
    bool hasEntry() const { return m_session.locationChoice.hasEntry(); }
    locations::Hop hop() const { return m_session.locationChoice.hop(); }
    int multihop() const;
    bool canChange() const { return settings::canChooseRelays(stored().relay); }
    bool hasRecents() const { return stored().recents.has_value(); }

    double part() const { return m_part; }
    void setPart(double part);

    QString menuTitle() const;
    QString newListName() const;
    bool canBeEntry() const { return canMoveTo(locations::Hop::Entry); }
    bool canBeExit() const { return canMoveTo(locations::Hop::Exit); }
    RowList *menuLists() { return &m_menuLists; }

    bool asksAboutRecents() const { return m_asksAboutRecents; }
    bool asksToDelete() const { return m_asksToDelete; }
    const QString &deletionQuestion() const { return m_deletionQuestion; }
    bool namesList() const { return m_namesList; }
    bool isNewList() const { return m_name.isNew(); }
    const QString &listName() const { return m_name.text(); }
    bool isNameWrong() const { return m_name.isWrong(stored().customLists); }
    QString nameHint() const { return m_name.hint(stored().customLists, m_session.catalog); }
    bool canSaveName() const {
        return m_namesList && !m_isSavingName && m_name.canSave(stored().customLists);
    }
    bool isSavingName() const { return m_isSavingName; }
    int longestName() const { return locations::longestListName; }

    // Scrolls to where the page has to start.
    Q_INVOKABLE void showStart();
    Q_INVOKABLE void rememberPosition(int row, qreal hidden);

    Q_INVOKABLE void showHop(int hop);
    Q_INVOKABLE void search(const QString &text);
    Q_INVOKABLE void choose(const QString &key);
    Q_INVOKABLE void unfold(const QString &key, bool isOpen);
    Q_INVOKABLE void removeFilter(const QString &key);

    Q_INVOKABLE void openFilter() { m_session.navigation.push(Route::Filter); }
    Q_INVOKABLE void setMultihop(int mode) {
        m_session.locationChoice.setMultihop(settings::Multihop(mode));
    }
    // Asks first, because the history goes with it.
    Q_INVOKABLE void switchRecents();
    Q_INVOKABLE void keepRecents();
    Q_INVOKABLE void disableRecents();

    // Everything below is about the row whose menu was opened last.
    Q_INVOKABLE void openMenu(const QString &key);
    Q_INVOKABLE void useAsEntry() { move(locations::Hop::Entry); }
    Q_INVOKABLE void useAsExit() { move(locations::Hop::Exit); }
    Q_INVOKABLE void addToList(const QString &list);
    Q_INVOKABLE void removeFromList();
    Q_INVOKABLE void askToDelete();
    Q_INVOKABLE void keepList();
    Q_INVOKABLE void deleteList();

    // For a list without a place, or with the one of the menu.
    Q_INVOKABLE void newList(bool withPlace);
    Q_INVOKABLE void editName();
    Q_INVOKABLE void typeName(const QString &text);
    Q_INVOKABLE void saveName();
    Q_INVOKABLE void cancelName();

signals:
    void changed();
    void menuChanged();
    void dialogChanged();
    // -1: the start.
    void positionRequested(int row, qreal hidden);
    void middleRequested(int row);
    void partChanged();
    // The page takes `part` from the one to the other now.
    void motionRequested(double from, double to);
    void rowsUnfolded(int first, int last);

private:
    const settings::Settings &stored() const { return m_session.service.settings(); }
    void onHopChanged();
    void update();
    // All but the rows on the screen.
    void refresh();
    void updateMenu();
    int rowOf(const QString &key) const;
    void scrollToStart();
    bool canMoveTo(locations::Hop hop) const;
    void move(locations::Hop hop);
    // Until the row is gone, or until it has failed.
    void markBusy(const QString &what, bool isBusy);
    void forgetGone();

    Session &m_session;
    const quint64 m_pageId;
    QString m_search;
    locations::Hop m_shownHop;
    locations::OpenPlaces m_open;
    locations::ScrollMemory m_scroll;
    bool m_isStarted = false;
    // The page has opened before the servers were there, and the user has not scrolled since.
    bool m_waitsForChosen = false;
    QSet<QString> m_busy;
    locations::LocationRows m_shown;
    RowsOf<locations::LocationRow> m_rows;
    // A place that unfolds or folds, with the rows as they are when it is open.
    struct Motion {
        QString key;
        bool opens = false;
        QList<locations::LocationRow> rows;
    };
    std::optional<Motion> m_motion;
    double m_part = 1;
    RowsOf<locations::FilterChip> m_chips;

    locations::RowTarget m_menuTarget;
    QString m_menuKey;
    RowsOf<ListEntry> m_menuLists;

    bool m_asksAboutRecents = false;
    // These stay while the dialogs fade away.
    bool m_asksToDelete = false;
    QString m_deletionQuestion;
    bool m_namesList = false;
    locations::ListName m_name;
    QString m_namedList;
    QList<relays::LocationId> m_newPlaces;
    bool m_isSavingName = false;
    int m_dialog = 0; // an answer for an older one doesn't count
};

} // namespace krtek::app
