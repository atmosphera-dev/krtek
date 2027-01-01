// SPDX-License-Identifier: GPL-3.0-or-later
#include "wireguard-controller.h"

#include "private-networks/editor-texts.h"
#include "private-networks/import-texts.h"
#include "private-networks/routed-ranges.h"
#include "private-networks/tunnel-texts.h"

#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::app {

using networks::WireGuardStep;

WireGuardController::WireGuardController(Session &session)
    : EditorController(session), m_import(session.networkCalls),
      m_deletionChange(session.policySaver), m_splitDns(session.catalog) {
    using Service = service::ServiceState;
    connect(&session.wireGuard, &WireGuard::changed, this, &WireGuardController::update);
    connect(&session.policySaver, &PolicySaver::policyChanged, this, &WireGuardController::update);
    connect(&session.service, &Service::networksChanged, this, &WireGuardController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &WireGuardController::update);
    connect(&m_import, &networks::ImportSession::changed, this,
            &WireGuardController::onImportChanged);
    connect(&m_import, &networks::ImportSession::saved, this, [this] {
        m_isSaved = true;
        closeSaved();
    });
    connect(&m_deletion, &networks::DeletionQuestion::changed, this, &WireGuardController::update);
    connect(&m_deletionChange, &networks::ChangeSession::changed, this,
            &WireGuardController::update);
    connect(&m_ranges, &FieldRows::edited, this, [this] { m_import.setRanges(m_ranges.texts()); });
    connect(&m_splitDns, &SplitDnsForm::edited, &m_import, &networks::ImportSession::setSplitDns);
    connect(&m_everySecond, &QTimer::timeout, this, &WireGuardController::update);
    // The page is on its way out, and gone a moment later.
    connect(&session.navigation, &Navigation::shownChanged, this, &WireGuardController::endForm);
    m_everySecond.setInterval(std::chrono::seconds(1));
    update();
}

QString WireGuardController::keyOf(const networks::Tunnel &tunnel) {
    return tunnel.id + u'/' + tunnel.importId;
}

void WireGuardController::update() {
    const auto tunnel = storedTunnel();
    const auto &policy = m_session.policySaver.policy();
    const auto &networks = m_session.service.networks();
    m_deletion.setExisting(tunnel ? QStringList{keyOf(*tunnel)} : QStringList());
    m_isSaved = m_isSaved && !tunnel;
    setStep(networks::wireGuardStep({.condition = m_session.policySaver.condition(),
                                     .hasTunnel = tunnel.has_value(),
                                     .hasPreview = m_import.state().preview.has_value(),
                                     .import = m_importStep,
                                     .isSaved = m_isSaved}));
    if (tunnel)
        m_tunnel = networks::tunnelPage(
            {.tunnel = *tunnel,
             .condition = m_session.policySaver.condition(),
             .isDamaged = networks::tunnelFault(*policy).has_value(),
             .splitDnsOn = policy->splitDns.enabled,
             .status = networks.tunnel,
             .local = networks.local,
             .deletion = networks.support.deleteTunnel,
             .now = m_session.account.now(),
             .isBusy = m_session.policySaver.isSaving() || m_deletion.isDeleted(keyOf(*tunnel))},
            m_session.catalog);
    const bool counts =
        tunnel && networks.tunnel && networks.tunnel->phase == networks::TunnelPhase::Connected;
    if (counts != m_everySecond.isActive())
        counts ? m_everySecond.start() : m_everySecond.stop();
    updateReview();
    updateFooter();
    emit changed();
}

void WireGuardController::setStep(WireGuardStep step) {
    if (step != m_step)
        endForm();
    m_step = step;
    setInnerStep(networks::isImportStep(step));
}

void WireGuardController::endForm() {
    if (networks::hasKeys(m_step))
        emit formEnded();
}

void WireGuardController::updateReview() {
    const auto &state = m_import.state();
    const auto &policy = m_session.policySaver.policy();
    const Catalog &catalog = m_session.catalog;
    m_review = networks::reviewPage(state, policy, catalog);
    if (!state.preview) {
        m_reviewedDraft.reset();
        return;
    }
    if (m_reviewedDraft != state.preview->draftId) {
        m_reviewedDraft = state.preview->draftId;
        m_firstRanges = state.ranges;
        m_ranges.setTexts(state.ranges);
    }
    const QString suggested =
        state.preview->routedRanges.isEmpty() ? m_firstRanges.value(0) : QString();
    m_ranges.setDescribe(
        [allowed = state.preview->allowedIps, suggested, &catalog](const QString &text) {
            return networks::describeRange(text, allowed, suggested, catalog);
        });
    if (state.splitDns)
        m_splitDns.show(*state.splitDns,
                        {.rules = policy ? policy->rules : QList<networks::LocalRule>(),
                         .tunnel = networks::dnsTunnel(*state.preview),
                         .isImport = true},
                        true);
}

void WireGuardController::updateFooter() {
    const auto &state = m_import.state();
    const auto &policy = m_session.policySaver.policy();
    const Catalog &catalog = m_session.catalog;
    Footer footer{.isSaving = state.isSaving};
    if (state.failure)
        footer.errorText = m_step == WireGuardStep::Review
                               ? networks::importSaveErrorText(*state.failure, catalog)
                               : networks::importErrorText(*state.failure, catalog);
    switch (m_step) {
    case WireGuardStep::Paste:
        footer.canSave = m_progress.isComplete;
        break;
    case WireGuardStep::File:
        footer.canSave = true;
        break;
    case WireGuardStep::Manual:
        footer.isDirty = m_progress.isStarted;
        footer.canSave = m_progress.isComplete;
        break;
    case WireGuardStep::Review:
        footer.isDirty = state.usesSplitDns || state.ranges != m_firstRanges;
        footer.canSave = policy && networks::canSaveImport(state, *policy);
        if (footer.errorText.isEmpty() && policy)
            footer.errorText =
                networks::problemText(networks::importProblem(state, *policy), catalog);
        break;
    default:
        footer = {};
    }
    setFooter(footer);
}

void WireGuardController::onImportChanged() {
    const auto &state = m_import.state();
    if (state.preview)
        m_importStep.reset();
    if (!state.isReading && std::exchange(m_readsFile, false) && state.failure)
        m_importStep = WireGuardStep::File;
    // Last, because without the service the page closes when it isn't kept any more.
    const auto keptPage =
        std::exchange(m_keptPage, state.isReading ? m_session.navigation.keepPage() : nullptr);
    update();
}

QString WireGuardController::note() const {
    if (m_step == WireGuardStep::Unavailable)
        return networks::policyConditionText(m_session.policySaver.condition(), m_session.catalog);
    return m_session.networkCalls.canImport()
               ? QString()
               : networks::problemText(networks::EditorProblem::Unsupported, m_session.catalog);
}

bool WireGuardController::canImport() const {
    return m_session.networkCalls.canImport() && !m_isChoosing && !isReading();
}

QVariantList WireGuardController::manualFields() const {
    QVariantList fields;
    for (const auto &field : networks::manualFields())
        fields << QVariantMap{
            {u"name"_s, field.name},
            {u"label"_s, networks::manualFieldLabel(field.name, m_session.catalog)},
            {u"isSecret"_s, field.isSecret}};
    return fields;
}

QString WireGuardController::deletionError() const {
    const auto &problem = m_deletionChange.problem();
    return m_deletion.hasFailed() && problem
               ? networks::deleteTunnelErrorText(networks::deletionError(*problem),
                                                 m_session.catalog)
               : QString();
}

void WireGuardController::switchTunnel(bool on) {
    m_session.wireGuard.switchTo(on);
}

void WireGuardController::setThroughMullvad(bool on) {
    m_session.wireGuard.setThroughMullvad(on);
}

void WireGuardController::openConditions() {
    m_session.navigation.push(Route::WireGuardAutoSwitch);
}

void WireGuardController::openSplitDns() {
    m_session.navigation.push(Route::SplitDns);
}

void WireGuardController::openRanges() {
    m_session.navigation.push(Route::WireGuardRanges);
}

void WireGuardController::askToDelete() {
    m_askedAbout = storedTunnel();
    if (m_askedAbout)
        m_deletion.ask(keyOf(*m_askedAbout));
}

void WireGuardController::cancelDeletion() {
    m_deletion.cancel();
}

void WireGuardController::confirmDeletion() {
    if (m_deletion.hasFailed() && m_deletionChange.problem() == networks::EditorProblem::Conflict)
        return askToDelete();
    if (!m_askedAbout || m_deletionChange.isSaving() || !m_deletion.confirm())
        return;
    const bool isStarted = m_deletionChange.deleteTunnel(
        [confirmed = *m_askedAbout](const networks::Policy &policy) {
            return networks::prepareTunnelDeletion(policy, confirmed);
        },
        [this](const networks::PolicyChange &change) { m_deletion.finish(!change.problem()); });
    if (!isStarted)
        m_deletion.finish(false);
}

void WireGuardController::paste() {
    m_progress = {};
    m_importStep = WireGuardStep::Paste;
    update();
}

void WireGuardController::enterManually() {
    m_progress = {};
    m_importStep = WireGuardStep::Manual;
    update();
}

void WireGuardController::chooseFile() {
    if (!canImport())
        return;
    m_isChoosing =
        m_session.fileChooser.open([self = QPointer(this), attempt = m_import.attempt()](
                                       FileChooser::Outcome outcome, const QString &path) {
            // The user can have left meanwhile.
            if (!self)
                return;
            if (attempt != self->m_import.attempt()) {
                self->cancelFileDialog();
            } else if (outcome == FileChooser::Outcome::NoPortal) {
                emit self->fileDialogNeeded();
            } else if (outcome == FileChooser::Outcome::Chosen) {
                self->takeFile(QUrl::fromLocalFile(path));
            } else {
                self->cancelFileDialog();
            }
        });
    update();
}

void WireGuardController::takeFile(const QUrl &file) {
    m_isChoosing = false;
    m_readsFile = true;
    m_import.previewFile(file.toLocalFile());
}

void WireGuardController::cancelFileDialog() {
    m_isChoosing = false;
    update();
}

void WireGuardController::noteText(const QString &text) {
    const bool isFilled = !QStringView(text).trimmed().isEmpty();
    m_progress = {.isStarted = isFilled, .isComplete = isFilled};
    updateFooter();
}

void WireGuardController::noteForm(const QVariantMap &form) {
    m_progress = networks::manualProgress(networks::readManualTunnel(form));
    updateFooter();
}

void WireGuardController::reviewText(const QString &text) {
    if (canSave())
        m_import.previewText(text);
}

void WireGuardController::reviewForm(const QVariantMap &form) {
    if (canSave())
        m_import.previewManual(networks::readManualTunnel(form));
}

void WireGuardController::setUsesSplitDns(bool on) {
    if (const auto &policy = m_session.policySaver.policy())
        m_import.setUsesSplitDns(on, *policy);
}

void WireGuardController::save() {
    if (m_step == WireGuardStep::File)
        return chooseFile();
    const auto &policy = m_session.policySaver.policy();
    if (m_step == WireGuardStep::Review && policy)
        m_import.confirm(*policy);
}

void WireGuardController::close() {
    m_importStep.reset();
    m_progress = {};
    m_import.cancel();
}

} // namespace krtek::app
