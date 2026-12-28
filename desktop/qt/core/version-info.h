// SPDX-License-Identifier: GPL-3.0-or-later
// Newer versions, and the progress of an upgrade.
#pragma once

#include <QObject>
#include <QString>
#include <QStringList>

#include <optional>

namespace krtek::versions {
Q_NAMESPACE

struct Upgrade {
    Q_GADGET
    Q_PROPERTY(QString version MEMBER version)
    Q_PROPERTY(QStringList changelog MEMBER changelog)
    Q_PROPERTY(QString verifiedInstaller MEMBER verifiedInstaller)

public:
    QString version{};
    QStringList changelog{};
    QString verifiedInstaller{}; // empty: none yet

    bool operator==(const Upgrade &) const = default;
};

struct VersionInfo {
    Q_GADGET
    Q_PROPERTY(bool supported MEMBER supported)

public:
    bool supported = true;
    std::optional<Upgrade> suggested{};

    bool operator==(const VersionInfo &) const = default;
};

enum class UpgradeStep {
    Unknown,
    DownloadStarted,
    Downloading,
    Aborted,
    VerifyingInstaller,
    VerifiedInstaller,
    Failed,
};
Q_ENUM_NS(UpgradeStep)

enum class UpgradeError { General, DownloadFailed, VerificationFailed };
Q_ENUM_NS(UpgradeError)

struct UpgradeEvent {
    Q_GADGET
    Q_PROPERTY(krtek::versions::UpgradeStep step MEMBER step)
    Q_PROPERTY(QString server MEMBER server)
    Q_PROPERTY(uint progress MEMBER progress)
    Q_PROPERTY(krtek::versions::UpgradeError error MEMBER error)

public:
    UpgradeStep step = UpgradeStep::Unknown;
    // With Downloading:
    QString server{};
    uint progress = 0; // percent
    std::optional<qint64> secondsLeft{};
    UpgradeError error = UpgradeError::General; // with Failed

    bool operator==(const UpgradeEvent &) const = default;
};

// The entries for Linux, without the names of the systems: "[linux, macOS] Text".
QStringList parseChangelog(const QString &text);

} // namespace krtek::versions
