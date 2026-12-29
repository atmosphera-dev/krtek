// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QObject>
#include <QPointer>

#include <functional>

namespace krtek {

class BackStep;

// What Back, Escape and Alt+Left are about when a page shows a step inside of itself, such as the review
// of an import. They leave the newest step then, and not the page.
class BackSteps {
public:
    // False when this page shows no step. A page that is sliding away doesn't count any more.
    bool goBack(quint64 pageId);

private:
    friend class BackStep;
    // They take themselves away again.
    QList<QPointer<BackStep>> m_steps;
};

// Belongs to what is behind a page, for as long as the page shows the step.
class BackStep : public QObject {
    Q_OBJECT

public:
    using Back = std::function<void()>;

    // `back` leaves the step, and can delete this object.
    BackStep(BackSteps &steps, quint64 pageId, Back back, QObject *parent = nullptr);

private:
    friend class BackSteps;
    const quint64 m_pageId;
    const Back m_back;
};

} // namespace krtek
