// SPDX-License-Identifier: GPL-3.0-or-later
#include "navigation.h"

#include <algorithm>
#include <utility>

namespace krtek {

Navigation::Navigation(QObject *parent, std::chrono::milliseconds resetDelay)
    : QObject(parent), m_entries{newEntry(Route::Launch, {}, PageTransition::None)},
      m_shown(m_entries.last()) {
    m_resetTimer.setSingleShot(true);
    m_resetTimer.setInterval(resetDelay);
    connect(&m_resetTimer, &QTimer::timeout, this, &Navigation::popAll);
}

void Navigation::push(Route route, const QVariantMap &arguments, PageTransition transition) {
    m_leaveGuard.leave([this, route, arguments, transition] {
        m_entries << newEntry(route, arguments, transition);
        changeShown(transition);
    });
}

void Navigation::pop() {
    m_leaveGuard.leave([this] { popNow(1); });
}

void Navigation::popAll() {
    m_leaveGuard.leave([this] { popNow(m_entries.size() - 1); });
}

void Navigation::popOrMain() {
    m_leaveGuard.leave([this] { popOrMainNow(); });
}

void Navigation::goBack() {
    m_leaveGuard.leave([this] {
        if (!m_backSteps.goBack(current().id))
            popOrMainNow();
    });
}

void Navigation::openFromFrame(Route route, const QList<Route> &sameRoutes) {
    if (current().route != route && !sameRoutes.contains(current().route))
        push(route);
}

void Navigation::reset(Route route, PageTransition transition) {
    m_entries = {newEntry(route, {}, transition)};
    changeShown(transition);
}

void Navigation::resetAbove(Route below, Route route, const QVariantMap &arguments) {
    m_entries = {newEntry(below, {}, PageTransition::None),
                 newEntry(route, arguments, PageTransition::Push)};
    changeShown(PageTransition::Push);
}

void Navigation::renew() {
    auto &entry = m_entries.last();
    entry = newEntry(entry.route, entry.arguments, entry.transition);
    changeShown(PageTransition::None);
}

void Navigation::forget(const std::function<bool(Route)> &isForgotten) {
    const quint64 currentId = current().id;
    m_entries.removeIf(
        [&](const PageEntry &entry) { return entry.id != currentId && isForgotten(entry.route); });
}

void Navigation::rememberScrollPosition(quint64 id, qreal position) {
    if (auto *entry = find(id))
        entry->scrollPosition = position;
}

QString Navigation::takePlace(quint64 id) {
    auto *entry = find(id);
    return entry ? entry->arguments.take(QStringLiteral("row")).toString() : QString();
}

void Navigation::rememberSection(quint64 id, const QString &section, bool open) {
    if (auto *entry = find(id))
        entry->openSections.insert(section, open);
}

std::shared_ptr<void> Navigation::keepPage() {
    ++m_keptPages;
    // Can be given back after this object is gone.
    return {nullptr, [self = QPointer(this)](void *) {
                if (self) {
                    --self->m_keptPages;
                    self->openBase();
                }
            }};
}

void Navigation::setConnectedToDaemon(bool connected) {
    m_isConnected = connected;
    openBase();
}

void Navigation::setWindowHidden(bool hidden) {
    if (hidden)
        m_resetTimer.start();
    else
        m_resetTimer.stop();
}

void Navigation::transitionFinished() {
    m_isChanging = false;
    if (const auto waiting = std::exchange(m_waiting, std::nullopt))
        changeShown(*waiting);
}

void Navigation::popNow(qsizetype count) {
    if (count < 1 || count >= m_entries.size())
        return;
    // The page that is left last says how.
    const auto transition = oppositeTransition(m_entries.at(m_entries.size() - count).transition);
    m_entries.resize(m_entries.size() - count);
    changeShown(transition);
}

void Navigation::popOrMainNow() {
    if (m_entries.size() > 1)
        popNow(1);
    else
        reset(Route::Main, PageTransition::Pop);
}

void Navigation::changeShown(PageTransition transition) {
    if (m_isChanging) {
        m_waiting = transition;
        return;
    }
    m_shown = current();
    m_isChanging = true;
    emit shownChanged(transition);
}

void Navigation::openBase() {
    const auto base = baseToOpen(m_base, navigationBase(m_isConnected), m_keptPages > 0);
    if (!base)
        return;
    m_base = *base;
    if (current().route != *base)
        reset(*base, stateTransition(current().route, *base));
}

PageEntry Navigation::newEntry(Route route, const QVariantMap &arguments,
                               PageTransition transition) {
    PageEntry entry;
    entry.route = route;
    entry.arguments = arguments;
    entry.id = ++m_lastId;
    entry.transition = transition;
    return entry;
}

PageEntry *Navigation::find(quint64 id) {
    const auto entry = std::ranges::find(m_entries, id, &PageEntry::id);
    return entry == m_entries.end() ? nullptr : &*entry;
}

} // namespace krtek
