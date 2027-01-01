// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "editor-controller.h"
#include "private-networks/deletion-question.h"
#include "private-networks/manual-tunnel.h"
#include "private-networks/tunnel-page.h"
#include "row-list.h"
#include "split-dns-form.h"

#include <QUrl>

namespace krtek::app {

// The tunnel, or the ways to add one. The pages of an import are steps of this one instead of pages in the
// history, because nothing about an import may outlive it.
//
// What the user pastes or types belongs in its field and nowhere else: this class passes it on and has no
// property for it. The page empties the fields with `formEnded()`.
class WireGuardController : public EditorController {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::networks::WireGuardStep step READ step NOTIFY changed)
    Q_PROPERTY(QString title READ title NOTIFY changed)
    // Of Choices and Unavailable: why it can't be used.
    Q_PROPERTY(QString note READ note NOTIFY changed)
    Q_PROPERTY(bool canImport READ canImport NOTIFY changed)
    // "Reading configuration...", with the fields locked.
    Q_PROPERTY(bool isReading READ isReading NOTIFY changed)
    // {name, label, isSecret}, in the order of the form
    Q_PROPERTY(QVariantList manualFields READ manualFields NOTIFY changed)
    Q_PROPERTY(krtek::networks::TunnelPage tunnel READ tunnel NOTIFY changed)
    Q_PROPERTY(krtek::networks::ReviewPage review READ review NOTIFY changed)
    Q_PROPERTY(krtek::FieldRows *ranges READ ranges CONSTANT)
    Q_PROPERTY(krtek::app::SplitDnsForm *splitDns READ splitDns CONSTANT)
    // "Delete WireGuard tunnel?"
    Q_PROPERTY(bool asksToDelete READ asksToDelete NOTIFY changed)
    Q_PROPERTY(QString deletionError READ deletionError NOTIFY changed)

public:
    explicit WireGuardController(Session &session);

    networks::WireGuardStep step() const { return m_step; }
    QString title() const { return networks::wireGuardTitle(m_step, m_session.catalog); }
    QString note() const;
    bool canImport() const;
    bool isReading() const { return m_import.state().isReading; }
    QVariantList manualFields() const;
    const networks::TunnelPage &tunnel() const { return m_tunnel; }
    const networks::ReviewPage &review() const { return m_review; }
    FieldRows *ranges() { return &m_ranges; }
    SplitDnsForm *splitDns() { return &m_splitDns; }
    bool asksToDelete() const { return m_deletion.isOpen(); }
    QString deletionError() const;

    // Tunnel
    Q_INVOKABLE void switchTunnel(bool on);
    Q_INVOKABLE void setThroughMullvad(bool on);
    Q_INVOKABLE void openConditions();
    Q_INVOKABLE void openSplitDns();
    Q_INVOKABLE void openRanges();
    Q_INVOKABLE void askToDelete();
    Q_INVOKABLE void cancelDeletion();
    // Asks again when another tunnel has taken the place of the one that the question was about.
    Q_INVOKABLE void confirmDeletion();

    // Choices
    Q_INVOKABLE void paste();
    Q_INVOKABLE void enterManually();
    Q_INVOKABLE void chooseFile(); // also "Try again"
    // The answers to `fileDialogNeeded()`.
    Q_INVOKABLE void takeFile(const QUrl &file);
    Q_INVOKABLE void cancelFileDialog();

    // Paste and Manual. Only whether something was typed is remembered.
    Q_INVOKABLE void noteText(const QString &text);
    Q_INVOKABLE void noteForm(const QVariantMap &form);
    Q_INVOKABLE void reviewText(const QString &text);
    Q_INVOKABLE void reviewForm(const QVariantMap &form); // by the names of `manualFields`

    // Review
    Q_INVOKABLE void setUsesSplitDns(bool on);
    Q_INVOKABLE void save() override;

signals:
    void changed();
    // Paste or Manual is over, for whatever reason. The page has to empty its fields now, while it still
    // has them.
    void formEnded();
    // This desktop has no portal for files, so the page has to show a dialog of its own.
    void fileDialogNeeded();

protected:
    // Closes the import, and stays on the page.
    void close() override;

private:
    void update();
    void setStep(networks::WireGuardStep step);
    void endForm();
    void updateFooter();
    void updateReview();
    void onImportChanged();
    std::optional<networks::Tunnel> storedTunnel() const { return m_session.wireGuard.tunnel(); }
    static QString keyOf(const networks::Tunnel &tunnel);

    networks::ImportSession m_import;
    // While something is read, so that it can be sent again when the service is back.
    std::shared_ptr<void> m_keptPage;
    std::optional<networks::WireGuardStep> m_importStep;
    networks::ManualProgress m_progress;
    bool m_isSaved = false;
    bool m_isChoosing = false;
    // The user is reading a file. The page about files is only there to say that it failed.
    bool m_readsFile = false;
    QStringList m_firstRanges;
    std::optional<QString> m_reviewedDraft;

    networks::ChangeSession m_deletionChange;
    networks::DeletionQuestion m_deletion;
    std::optional<networks::Tunnel> m_askedAbout;

    networks::WireGuardStep m_step = networks::WireGuardStep::Nothing;
    networks::TunnelPage m_tunnel;
    networks::ReviewPage m_review;
    FieldRows m_ranges;
    SplitDnsForm m_splitDns;
    // "Last handshake 7 s ago"
    QTimer m_everySecond;
};

} // namespace krtek::app
