// SPDX-License-Identifier: GPL-3.0-or-later
#include "split-tunneling-controller.h"

#include <QPointer>

#include <algorithm>
#include <utility>

namespace krtek::app {

using desktop::App;
using desktop::AppNotice;

SplitTunnelingController::SplitTunnelingController(Session &session) : m_session(session) {
    connect(&session.service, &service::ServiceState::connected, this,
            &SplitTunnelingController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &SplitTunnelingController::update);
    session.apps.read(session.catalog.language()).then(this, [this](const QList<App> &apps) {
        m_input.apps = apps;
        update();
    });
    update();
}

void SplitTunnelingController::update() {
    m_input.isSupported = m_session.service.isSplitTunnelSupported();
    m_state = desktop::splitTunnelingPage(m_input, m_session.catalog);
    m_rows.setRows(desktop::appRows(m_input));
    emit changed();
}

void SplitTunnelingController::search(const QString &text) {
    m_input.search = text;
    update();
}

void SplitTunnelingController::press(const QString &key) {
    const auto apps = m_input.apps.value_or(QList<App>());
    const auto app = std::ranges::find(apps, key, &App::path);
    if (app == apps.end())
        return;
    const auto notice = desktop::noticeBefore(*app, m_input.isSupported);
    if (notice == AppNotice::None)
        return start(app->command);
    m_askedCommand = app->command;
    showNotice(notice, app->name);
}

void SplitTunnelingController::explainSupport() {
    showNotice(AppNotice::NotSupported);
}

void SplitTunnelingController::showNotice(AppNotice notice, const QString &name) {
    m_dialog = desktop::appDialog(notice, name, m_session.catalog);
    m_showsDialog = true;
    emit changed();
}

void SplitTunnelingController::closeDialog() {
    m_showsDialog = false;
    if (std::exchange(m_hasFailedMeanwhile, false))
        return sayNotStarted();
    emit changed();
}

void SplitTunnelingController::startAnyway() {
    closeDialog();
    start(m_askedCommand);
}

void SplitTunnelingController::start(const std::optional<QStringList> &command) {
    if (!command)
        return showNotice(AppNotice::NoCommand);
    m_session.apps.start(*command).then(this, [this](bool hasStarted) {
        if (!hasStarted)
            sayNotStarted();
    });
}

void SplitTunnelingController::sayNotStarted() {
    // The question that the user is reading comes first.
    if (m_showsDialog)
        m_hasFailedMeanwhile = true;
    else
        showNotice(AppNotice::NotStarted);
}

void SplitTunnelingController::chooseFile() {
    const auto &catalog = m_session.catalog;
    m_isChoosing = m_session.fileChooser.open(
        [self = QPointer(this)](FileChooser::Outcome outcome, const QString &path) {
            // The user can have left meanwhile.
            if (!self)
                return;
            if (outcome == FileChooser::Outcome::NoPortal)
                emit self->fileDialogNeeded();
            else if (outcome == FileChooser::Outcome::Chosen)
                self->takeFile(QUrl::fromLocalFile(path));
            else
                self->cancelFileDialog();
        },
        {.acceptText = catalog.text(translatable("split-tunneling-view", "Launch"))});
    emit changed();
}

void SplitTunnelingController::takeFile(const QUrl &file) {
    cancelFileDialog();
    start(desktop::commandOfFile(file.toLocalFile()));
}

void SplitTunnelingController::cancelFileDialog() {
    m_isChoosing = false;
    emit changed();
}

} // namespace krtek::app
