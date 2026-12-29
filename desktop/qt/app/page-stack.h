// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"

#include <QAbstractListModel>
#include <QUrl>
#include <qqmlregistration.h>

#include <vector>

namespace krtek::app {

// The pages in the right column: the open one, and for a moment the one that leaves. The view moves them
// from `slideFrom` to `slideTo` and then calls `finishSlide()`.
class PageStack : public QAbstractListModel {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")

public:
    enum Role {
        IdRole = Qt::UserRole,
        FileRole,
        ControllerRole,
        ScrollPositionRole,
        PlaceRole,
        LeavingRole,
        SlideRole,
    };

    explicit PageStack(Session &session, QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    Q_INVOKABLE void finishSlide();
    // For when the user comes back to the page.
    Q_INVOKABLE void rememberScrollPosition(quint64 pageId, qreal position);

signals:
    // Another page has been added, and the ones before it leave.
    void slideStarted();
    // The new page is in its place, and no other one waits.
    void settled();

private:
    struct Page {
        quint64 id = 0;
        QUrl file;
        std::unique_ptr<QObject> controller;
        std::optional<qreal> scrollPosition;
        QString place;
        PageSlide slide;
        bool leaving = false;
    };
    void onShownChanged(PageTransition transition);
    void append(PageTransition transition);

    Session &m_session;
    std::vector<Page> m_pages;
    bool m_isSliding = false;
};

} // namespace krtek::app
