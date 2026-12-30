// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/import-session.h"

#include "private-networks/import-texts.h"
#include "private-networks/policy-rules.h"
#include "private-networks/routed-ranges.h"

#include <QPointer>

#include <utility>

namespace krtek::networks {
namespace {

std::optional<SplitDns> splitDnsToSave(const ImportState &state, const Policy &policy) {
    if (!state.preview || !state.usesSplitDns || !state.splitDns || !policy.supportsSplitDnsPaths)
        return {};
    return splitDnsForImport(*state.splitDns, policy.rules, *state.preview);
}

ImportConfirmation confirmationOf(const ImportState &state, const Policy &policy) {
    ImportConfirmation confirmation{.draftId = state.preview->draftId,
                                    .splitDns = splitDnsToSave(state, policy)};
    if (const auto ranges = filledTexts(state.ranges); ranges != state.preview->routedRanges)
        confirmation.routedRanges = ranges;
    return confirmation;
}

} // namespace

MaybeProblem importProblem(const ImportState &state, const Policy &policy) {
    if (const auto problem = rangesProblem(filledTexts(state.ranges), policy))
        return problem;
    return state.usesSplitDns && !splitDnsToSave(state, policy)
               ? MaybeProblem(EditorProblem::SplitDnsIncomplete)
               : std::nullopt;
}

bool canSaveImport(const ImportState &state, const Policy &policy) {
    const bool isGone = state.failure && isDraftGone(*state.failure);
    return state.preview && !state.isSaving && !isGone && !importProblem(state, policy);
}

ImportSession::ImportSession(ImportCalls &calls, QObject *parent)
    : QObject(parent), m_calls(calls) {}

ImportSession::~ImportSession() {
    if (m_state.preview)
        release(m_state.preview->draftId);
}

bool ImportSession::begin() {
    if (m_state.isReading || m_state.isSaving || m_state.preview)
        return false;
    ++m_attempt;
    m_state = {};
    if (!m_calls.canImport()) {
        fail({ImportProblem::Unsupported});
        return false;
    }
    m_state.isReading = true;
    return announce();
}

bool ImportSession::announce() {
    const quint64 attempt = m_attempt;
    emit changed();
    return attempt == m_attempt;
}

void ImportSession::previewText(const QString &text) {
    if (begin())
        send(readImportText(text));
}

void ImportSession::previewManual(const ManualTunnel &typed) {
    if (!begin())
        return;
    read([this, tunnel = SecretTunnel(typed)] { return m_calls.previewManualImport(tunnel); });
}

void ImportSession::previewFile(const QString &path) {
    if (!begin())
        return;
    m_calls.readFile(path).then(this, [this, attempt = m_attempt](const ImportContents &contents) {
        if (attempt == m_attempt)
            send(contents);
    });
}

void ImportSession::send(const ImportContents &contents) {
    if (!contents)
        return fail(contents.error());
    read([this, utf8 = contents.value()] { return m_calls.previewImport(utf8); });
}

void ImportSession::read(const Read &ask) {
    m_sendAgain = ask;
    await(ask());
}

// Reading changes nothing, so it can be repeated. Only once: the service may have gone away because of it.
void ImportSession::readAgain() {
    m_calls.serviceIsBack().then(this, [this, attempt = m_attempt](bool isBack) {
        if (attempt != m_attempt)
            return;
        const Read ask = std::exchange(m_sendAgain, nullptr);
        if (isBack)
            await(ask());
        else
            fail({ImportProblem::Unavailable});
    });
}

// Also when the page is gone by then: the draft has to be released all the same.
void ImportSession::await(const ImportCalls::Answer<ImportPreview> &answer) {
    ImportCalls::Answer<ImportPreview>(answer).then(
        [session = QPointer(this), attempt = m_attempt,
         &calls = m_calls](const Result<ImportPreview, ImportError> &result) {
            if (session && session->m_attempt == attempt)
                session->takePreview(result);
            else if (result)
                calls.cancelImport(result.value().draftId);
        });
}

void ImportSession::takePreview(const Result<ImportPreview, ImportError> &result) {
    if (!result && result.error().problem == ImportProblem::Unavailable && m_sendAgain)
        return readAgain();
    if (!result)
        return fail(result.error());
    m_sendAgain = nullptr;
    m_state = {.preview = result.value(), .ranges = initialRanges(result.value())};
    emit changed();
}

void ImportSession::fail(const ImportError &error) {
    m_sendAgain = nullptr;
    m_state = {.failure = error};
    emit changed();
}

void ImportSession::setRanges(const QStringList &ranges) {
    if (!canEdit())
        return;
    m_state.ranges = ranges;
    emit changed();
}

void ImportSession::setUsesSplitDns(bool on, const Policy &policy) {
    if (!canEdit() || !policy.supportsSplitDnsPaths)
        return;
    if (on && !m_state.splitDns) {
        m_state.splitDns = initialSplitDnsDraft(policy, dnsTunnel(*m_state.preview));
        // The domains that are there already go on with the new tunnel.
        m_state.splitDns->domains = splitDnsDraft(policy.splitDns).domains;
    }
    m_state.usesSplitDns = on;
    emit changed();
}

void ImportSession::setSplitDns(const SplitDnsDraft &draft) {
    if (!canEdit() || !m_state.usesSplitDns)
        return;
    m_state.splitDns = draft;
    emit changed();
}

void ImportSession::confirm(const Policy &policy) {
    if (!canSaveImport(m_state, policy))
        return;
    m_state.isSaving = true;
    m_state.failure.reset();
    if (!announce())
        return;
    m_confirmation = std::make_shared<Confirmation>(Confirmation{.isRunning = true});
    m_calls.confirmImport(confirmationOf(m_state, policy))
        .then([session = QPointer(this), attempt = m_attempt, &calls = m_calls,
               confirmation = m_confirmation](const Result<Done, ImportError> &result) {
            confirmation->isRunning = false;
            for (const QString &draftId : std::exchange(confirmation->releases, {}))
                calls.cancelImport(draftId);
            if (session && session->m_attempt == attempt)
                session->takeConfirmation(result);
        });
}

void ImportSession::takeConfirmation(const Result<Done, ImportError> &result) {
    m_state.isSaving = false;
    if (result)
        m_state = {};
    else
        m_state.failure = result.error();
    emit changed();
    if (result)
        emit saved();
}

void ImportSession::cancel() {
    ++m_attempt;
    m_sendAgain = nullptr;
    const auto preview = std::exchange(m_state, {}).preview;
    if (preview)
        release(preview->draftId);
    emit changed();
}

void ImportSession::release(const QString &draftId) {
    if (m_confirmation->isRunning)
        m_confirmation->releases << draftId;
    else
        m_calls.cancelImport(draftId);
}

} // namespace krtek::networks
