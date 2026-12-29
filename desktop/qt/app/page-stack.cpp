// SPDX-License-Identifier: GPL-3.0-or-later
#include "page-stack.h"

#include "page-kinds.h"

#include <QQmlEngine>

using namespace Qt::StringLiterals;

namespace krtek::app {

PageStack::PageStack(Session &session, QObject *parent)
    : QAbstractListModel(parent), m_session(session) {
    append(PageTransition::None);
    connect(&session.navigation, &Navigation::shownChanged, this, &PageStack::onShownChanged);
}

void PageStack::append(PageTransition transition) {
    const auto &entry = m_session.navigation.shown();
    const auto kind = pageKind(entry.route);
    auto controller = kind.makeController(m_session, entry);
    // It belongs to the page here, never to QML.
    QQmlEngine::setObjectOwnership(controller.get(), QQmlEngine::CppOwnership);
    const int row = int(m_pages.size());
    beginInsertRows({}, row, row);
    m_pages.push_back({.id = entry.id,
                       .file = QUrl(u"qrc:/qt/qml/Krtek/App/"_s + kind.file),
                       .controller = std::move(controller),
                       .scrollPosition = entry.scrollPosition,
                       .place = m_session.navigation.takePlace(entry.id),
                       .slide = pageSlide(transition, false)});
    endInsertRows();
}

void PageStack::onShownChanged(PageTransition transition) {
    for (auto &page : m_pages) {
        page.leaving = true;
        page.slide = pageSlide(transition, true);
    }
    emit dataChanged(index(0), index(int(m_pages.size()) - 1), {LeavingRole, SlideRole});
    append(transition);
    m_isSliding = true;
    emit slideStarted();
}

void PageStack::finishSlide() {
    if (!m_isSliding)
        return;
    m_isSliding = false;
    const int last = int(m_pages.size()) - 1;
    beginRemoveRows({}, 0, last - 1);
    // The controllers go after the pages that show them.
    std::vector<Page> gone(std::make_move_iterator(m_pages.begin()),
                           std::make_move_iterator(m_pages.end() - 1));
    m_pages.erase(m_pages.begin(), m_pages.end() - 1);
    endRemoveRows();
    for (auto &page : gone)
        page.controller.release()->deleteLater();
    // A page that has waited starts the next slide.
    m_session.navigation.transitionFinished();
    if (!m_isSliding)
        emit settled();
}

void PageStack::rememberScrollPosition(quint64 pageId, qreal position) {
    m_session.navigation.rememberScrollPosition(pageId, position);
}

int PageStack::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : int(m_pages.size());
}

QVariant PageStack::data(const QModelIndex &index, int role) const {
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const auto &page = m_pages.at(size_t(index.row()));
    switch (role) {
    case IdRole:
        return page.id;
    case FileRole:
        return page.file;
    case ControllerRole:
        return QVariant::fromValue(page.controller.get());
    case ScrollPositionRole:
        return page.scrollPosition ? QVariant(*page.scrollPosition) : QVariant();
    case PlaceRole:
        return page.place;
    case LeavingRole:
        return page.leaving;
    case SlideRole:
        return QVariant::fromValue(page.slide);
    default:
        return {};
    }
}

QHash<int, QByteArray> PageStack::roleNames() const {
    return {{IdRole, "pageId"_ba},
            {FileRole, "file"_ba},
            {ControllerRole, "controller"_ba},
            {ScrollPositionRole, "scrollPosition"_ba},
            {PlaceRole, "place"_ba},
            {LeavingRole, "leaving"_ba},
            {SlideRole, "slide"_ba}};
}

} // namespace krtek::app
