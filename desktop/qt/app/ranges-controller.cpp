// SPDX-License-Identifier: GPL-3.0-or-later
#include "ranges-controller.h"

#include "private-networks/editor-texts.h"
#include "private-networks/routed-ranges.h"
#include "private-networks/tunnel-page.h"

namespace krtek::app {

RangesController::RangesController(Session &session) : EditorController(session) {
    const auto tunnel = session.wireGuard.tunnel();
    if (!tunnel) {
        closeLater();
        return;
    }
    m_editor = std::make_unique<networks::RangesEditor>(session.policySaver, *tunnel);
    connect(m_editor.get(), &networks::Editor::changed, this, &RangesController::update);
    connect(m_editor.get(), &networks::Editor::saved, this, &RangesController::closeSaved);
    connect(&session.catalog, &Catalog::languageChanged, this, &RangesController::update);
    update();
}

QStringList RangesController::defaultRoutes() const {
    return m_editor ? networks::defaultRoutes(m_editor->shown().allowedIps) : QStringList();
}

void RangesController::update() {
    const Catalog &catalog = m_session.catalog;
    m_editor->ranges().setDescribe(
        [allowed = m_editor->shown().allowedIps, &catalog](const QString &text) {
            return networks::describeRange(text, allowed, {}, catalog);
        });
    setFooter({.isDirty = m_editor->isDirty(),
               .outlastsService = true,
               .isSaving = m_editor->isSaving(),
               .canSave = m_editor->isDirty() && !m_editor->isSaving(),
               .errorText = networks::problemText(m_editor->problem(), catalog)});
}

void RangesController::save() {
    if (m_editor)
        m_editor->save();
}

} // namespace krtek::app
