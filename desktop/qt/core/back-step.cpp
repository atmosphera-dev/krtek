// SPDX-License-Identifier: GPL-3.0-or-later
#include "back-step.h"

#include <algorithm>
#include <utility>

namespace krtek {

bool BackSteps::goBack(quint64 pageId) {
    m_steps.removeIf([](const QPointer<BackStep> &step) { return !step; });
    const auto newest =
        std::find_if(m_steps.crbegin(), m_steps.crend(),
                     [pageId](const auto &step) { return step->m_pageId == pageId; });
    if (newest == m_steps.crend())
        return false;
    // The step can be gone before it has returned.
    const auto back = (*newest)->m_back;
    back();
    return true;
}

BackStep::BackStep(BackSteps &steps, quint64 pageId, Back back, QObject *parent)
    : QObject(parent), m_pageId(pageId), m_back(std::move(back)) {
    steps.m_steps << this;
}

} // namespace krtek
