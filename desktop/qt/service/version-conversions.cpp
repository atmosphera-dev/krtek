// SPDX-License-Identifier: GPL-3.0-or-later
#include "version-conversions.h"

namespace krtek::service {
namespace {

versions::UpgradeError readUpgradeError(rpc::AppUpgradeError::Error error) {
    using From = rpc::AppUpgradeError::Error;
    switch (error) {
    case From::DOWNLOAD_FAILED:
        return versions::UpgradeError::DownloadFailed;
    case From::VERIFICATION_FAILED:
        return versions::UpgradeError::VerificationFailed;
    case From::GENERAL_ERROR:
        break;
    }
    return versions::UpgradeError::General;
}

} // namespace

versions::VersionInfo readVersionInfo(const rpc::AppVersionInfo &from) {
    versions::VersionInfo info{.supported = from.supported()};
    if (from.hasSuggestedUpgrade()) {
        const auto &upgrade = from.suggestedUpgrade();
        info.suggested = {.version = upgrade.version(),
                          .changelog = versions::parseChangelog(upgrade.changelog()),
                          .verifiedInstaller =
                              valueOf(upgrade, &rpc::SuggestedUpgrade::hasVerifiedInstallerPath,
                                      &rpc::SuggestedUpgrade::verifiedInstallerPath)};
    }
    return info;
}

versions::UpgradeEvent readUpgradeEvent(const rpc::AppUpgradeEvent &from) {
    using enum versions::UpgradeStep;
    if (from.hasDownloadStarting())
        return {.step = DownloadStarted};
    if (from.hasDownloadProgress()) {
        const auto &progress = from.downloadProgress();
        versions::UpgradeEvent event{
            .step = Downloading, .server = progress.server(), .progress = progress.progress()};
        if (progress.hasTimeLeft())
            event.secondsLeft = progress.timeLeft().seconds();
        return event;
    }
    if (from.hasUpgradeAborted())
        return {.step = Aborted};
    if (from.hasVerifyingInstaller())
        return {.step = VerifyingInstaller};
    if (from.hasVerifiedInstaller())
        return {.step = VerifiedInstaller};
    if (from.hasError())
        return {.step = Failed, .error = readUpgradeError(from.error().error())};
    return {};
}

} // namespace krtek::service
