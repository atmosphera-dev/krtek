// SPDX-License-Identifier: GPL-3.0-or-later
#include "overrides-controllers.h"

#include <QFileInfo>

using namespace Qt::StringLiterals;

namespace krtek::app {

OverridesController::OverridesController(Session &session) : m_session(session) {
    m_resultTime.setSingleShot(true);
    m_resultTime.setInterval(session.options.importResultTime);
    connect(&m_resultTime, &QTimer::timeout, this, [this] { setResult({}); });
    connect(&session.service, &service::ServiceState::settingsChanged, this,
            &OverridesController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &OverridesController::update);
    if (session.overridesImport.takeSubmitted())
        showResultOf(session.overridesImport.importText(), {});
    update();
}

void OverridesController::openText() {
    m_session.navigation.push(Route::SettingsTextImport, {}, PageTransition::Show);
}

void OverridesController::chooseFile() {
    const FileQuestion question{.acceptText = m_session.catalog.text(translatable("", "Import")),
                                .typeName = u"Krtek settings file"_s,
                                .pattern = u"*.json"_s};
    m_session.fileChooser.open(
        [self = QPointer(this)](FileChooser::Outcome outcome, const QString &path) {
            if (!self)
                return;
            if (outcome == FileChooser::Outcome::NoPortal)
                emit self->fileDialogNeeded();
            else if (outcome == FileChooser::Outcome::Chosen)
                self->importFile(path);
        },
        question);
}

void OverridesController::importFile(const QString &path) {
    showResultOf(m_session.overridesImport.importFile(path), QFileInfo(path).fileName());
}

void OverridesController::showResultOf(const OverridesImport::Saved &saved,
                                       const QString &fileName) {
    OverridesImport::Saved(saved).then(this, [this, fileName](bool worked) {
        setResult(settings::ImportResult{.worked = worked, .fileName = fileName});
    });
}

void OverridesController::setResult(const std::optional<settings::ImportResult> &result) {
    m_result = result;
    if (result)
        m_resultTime.start();
    else
        m_resultTime.stop();
    update();
}

void OverridesController::ask(bool asks) {
    m_asksToClear = asks;
    emit changed();
}

void OverridesController::clear() {
    m_session.overridesImport.clear();
    setResult({});
    ask(false);
}

void OverridesController::update() {
    m_state = settings::overridesPage(!m_session.service.settings().relayOverrides.isEmpty(),
                                      m_result, m_session.catalog);
    emit changed();
}

OverridesTextController::OverridesTextController(Session &session) : m_session(session) {
    connect(&session.overridesImport, &OverridesImport::textChanged, this,
            &OverridesTextController::changed);
}

void OverridesTextController::save() {
    m_session.overridesImport.submit();
    m_session.navigation.popOrMain();
}

} // namespace krtek::app
