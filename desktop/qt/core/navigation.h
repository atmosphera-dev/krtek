// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "back-step.h"
#include "navigation-guard.h"
#include "navigation-rules.h"

#include <QHash>
#include <QList>
#include <QTimer>
#include <QVariantMap>

#include <chrono>
#include <memory>

namespace krtek {

// A page that is open or that the user can go back to.
struct PageEntry {
    Route route = Route::Launch;
    // What the page is about, for example the id of a rule.
    QVariantMap arguments;
    // Different for each page that was ever opened, also for the same route.
    quint64 id = 0;
    PageTransition transition = PageTransition::None;
    // How the user left it, for when they come back. A page that was never scrolled has no position.
    std::optional<qreal> scrollPosition;
    QHash<QString, bool> openSections;
};

// Which page is open, and the way back from it.
//
// `current` is the page that is open for all decisions. `shown` is the one on the screen, which lags
// behind while pages are sliding: `transitionFinished` has to be called after each `shownChanged`.
class Navigation : public QObject {
    Q_OBJECT

public:
    explicit Navigation(QObject *parent = nullptr,
                        std::chrono::milliseconds resetDelay = std::chrono::minutes(2));

    const PageEntry &current() const { return m_entries.last(); }
    const PageEntry &shown() const { return m_shown; }
    qsizetype length() const { return m_entries.size(); }
    LeaveGuard &leaveGuard() { return m_leaveGuard; }
    BackSteps &backSteps() { return m_backSteps; }

    // The user leaves the page with these, so an editor with changes can ask first.
    void push(Route route, const QVariantMap &arguments = {},
              PageTransition transition = PageTransition::Push);
    void pop();
    void popAll();
    // One page back, or the main page for one that has nothing before it.
    void popOrMain();
    // The button, Escape and Alt+Left. A step inside of the page is left before the page.
    void goBack();
    // From the gear and the account, which are there on every page, also on those that they open.
    void openFromFrame(Route route, const QList<Route> &sameRoutes = {});

    // For when the page can't stay, for example without the service. Doesn't ask.
    void reset(Route route, PageTransition transition = PageTransition::None);
    // The same, but the user can go back from it to `below`.
    void resetAbove(Route below, Route route, const QVariantMap &arguments = {});
    // Opens the current page again, without anything that it knows or that the user has done there.
    void renew();
    // Takes pages out of what the user can go back to. The current one always stays.
    void forget(const std::function<bool(Route)> &isForgotten);

    // What a page has to look like again. A page that is gone already is ignored.
    void rememberScrollPosition(quint64 id, qreal position);
    // The row that the page was opened for. Only the first time: when the user comes back, the page is where
    // they have left it.
    QString takePlace(quint64 id);
    void rememberSection(quint64 id, const QString &section, bool open);

    // Keeps the page while the service is away, for as long as somebody has the result.
    [[nodiscard]] std::shared_ptr<void> keepPage();
    void setConnectedToDaemon(bool connected);

    // Hidden for a while, the app goes back to its first page.
    void setWindowHidden(bool hidden);

    void transitionFinished();

signals:
    // The page on the screen has to change, with this transition.
    void shownChanged(krtek::PageTransition transition);

private:
    void popNow(qsizetype count);
    void popOrMainNow();
    void changeShown(PageTransition transition);
    void openBase();
    PageEntry newEntry(Route route, const QVariantMap &arguments, PageTransition transition);
    PageEntry *find(quint64 id);

    LeaveGuard m_leaveGuard;
    BackSteps m_backSteps;
    quint64 m_lastId = 0;
    // The way from the first page to the current one. Never empty.
    QList<PageEntry> m_entries;

    PageEntry m_shown;
    bool m_isChanging = false;
    // A page that opens during a change waits. Only the last one counts.
    std::optional<PageTransition> m_waiting;

    Route m_base = Route::Launch;
    bool m_isConnected = false;
    int m_keptPages = 0;
    QTimer m_resetTimer;
};

} // namespace krtek
