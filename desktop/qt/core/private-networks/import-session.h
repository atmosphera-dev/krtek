// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/import-file.h"
#include "private-networks/split-dns-draft.h"

#include <QFuture>
#include <QObject>

#include <functional>
#include <memory>

namespace krtek::networks {

// What an import needs from the service and from the files of this computer. It has to live longer
// than each import, because a draft is released after its page is gone.
class ImportCalls {
public:
    template <typename Value> using Answer = QFuture<Result<Value, ImportError>>;

    virtual ~ImportCalls() = default;
    // False when this service can't import. Then keys and files are left alone.
    virtual bool canImport() const = 0;
    virtual Answer<SecretBytes> readFile(const QString &path) = 0;
    virtual Answer<ImportPreview> previewImport(const SecretBytes &utf8) = 0;
    virtual Answer<ImportPreview> previewManualImport(const SecretTunnel &typed) = 0;
    virtual Answer<Done> confirmImport(const ImportConfirmation &confirmation) = 0;
    virtual Answer<Done> cancelImport(const QString &draftId) = 0;
    // For a call that got no answer: true once the service is back. False if it stays away, or if it was there
    // all the time and said itself that it can't.
    virtual QFuture<bool> serviceIsBack() = 0;
};

struct ImportState {
    bool isReading = false;
    bool isSaving = false;
    // There once the service has read the configuration, which opens the review.
    std::optional<ImportPreview> preview{};
    QStringList ranges{};
    bool usesSplitDns = false;
    std::optional<SplitDnsDraft> splitDns{};
    std::optional<ImportError> failure{};
};

// The first thing to correct in the review.
MaybeProblem importProblem(const ImportState &state, const Policy &policy);
bool canSaveImport(const ImportState &state, const Policy &policy);

// One import, from reading the configuration to saving or cancelling. What the user pasted or typed
// only passes through; it is never part of the state. While the service is away it waits here to be sent once
// more, and is overwritten as soon as it was read or the user leaves. The service holds the keys until the
// import is confirmed or cancelled, so a draft is always released, whenever its preview arrives.
class ImportSession : public QObject {
    Q_OBJECT

public:
    explicit ImportSession(ImportCalls &calls, QObject *parent = nullptr);
    ~ImportSession() override;

    const ImportState &state() const { return m_state; }

    // Nothing happens while an import is being read or reviewed.
    void previewText(const QString &text);
    void previewManual(const ManualTunnel &typed);
    void previewFile(const QString &path);
    // Goes up when the user leaves, so that a file that they choose afterwards can be ignored.
    quint64 attempt() const { return m_attempt; }

    void setRanges(const QStringList &ranges);
    // Turning it off keeps what was filled in, for turning it on again.
    void setUsesSplitDns(bool on, const Policy &policy);
    void setSplitDns(const SplitDnsDraft &draft);

    void confirm(const Policy &policy);
    // Leaves the import. Safe at any time, also when nothing was started.
    void cancel();

signals:
    void changed();
    // The tunnel is saved.
    void saved();

private:
    struct Confirmation {
        bool isRunning = false;
        // Drafts whose release has to wait, so that it doesn't overtake the confirmation.
        QStringList releases{};
    };

    bool begin();
    // Tells about a change. False if somebody who heard of it has cancelled the import.
    bool announce();
    using Read = std::function<ImportCalls::Answer<ImportPreview>()>;

    void send(const ImportContents &contents);
    void read(const Read &ask);
    void readAgain();
    void await(const ImportCalls::Answer<ImportPreview> &answer);
    void takePreview(const Result<ImportPreview, ImportError> &result);
    void takeConfirmation(const Result<Done, ImportError> &result);
    void fail(const ImportError &error);
    void release(const QString &draftId);
    bool canEdit() const { return m_state.preview && !m_state.isSaving; }

    ImportCalls &m_calls;
    ImportState m_state;
    quint64 m_attempt = 0;
    // Holds what the user pasted or typed, until it was read or can't be sent again.
    Read m_sendAgain;
    std::shared_ptr<Confirmation> m_confirmation = std::make_shared<Confirmation>();
};

} // namespace krtek::networks
