// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/import-texts.h"

#include "private-networks/editor-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

Message faultMessage(SettingFault fault) {
    switch (fault) {
    case SettingFault::Wrong:
        return translatable("wireguard-tunnel-feature", "%(setting)s has a wrong value.");
    case SettingFault::Missing:
        return translatable("wireguard-tunnel-feature", "%(setting)s is missing.");
    case SettingFault::Twice:
        return translatable("wireguard-tunnel-feature", "%(setting)s is there twice.");
    }
    Q_UNREACHABLE_RETURN(faultMessage(SettingFault::Wrong));
}

Message importMessage(ImportProblem problem) {
    switch (problem) {
    case ImportProblem::InvalidInput:
        return translatable("wireguard-tunnel-feature",
                            "This is not a WireGuard or AmneziaWG configuration.");
    case ImportProblem::InputTooLarge:
        return translatable("wireguard-tunnel-feature", "This configuration is too large.");
    case ImportProblem::LinkDamaged:
        return translatable("wireguard-tunnel-feature",
                            "This link is cut off or changed. Copy the whole link again.");
    case ImportProblem::LinkTooNew:
        return translatable("wireguard-tunnel-feature",
                            "This link was made by a newer Amnezia version.");
    case ImportProblem::SubscriptionLink:
        return translatable("wireguard-tunnel-feature",
                            "Amnezia Premium and Free keys aren’t supported.");
    case ImportProblem::AdminLink:
        return translatable("wireguard-tunnel-feature",
                            "This link gives full access to a server. Share a connection instead.");
    case ImportProblem::UnsupportedProtocol:
        return translatable("wireguard-tunnel-feature",
                            "This link uses a protocol Krtek doesn’t support.");
    case ImportProblem::SeveralConnections:
        return translatable("wireguard-tunnel-feature",
                            "This link has several connections. Share just one.");
    case ImportProblem::NoClientConfiguration:
        return translatable("wireguard-tunnel-feature", "This link has no connection to import.");
    case ImportProblem::InvalidSetting:
        return faultMessage(SettingFault::Wrong);
    case ImportProblem::FileUnreadable:
        return translatable("wireguard-tunnel-feature", "This file can’t be opened.");
    case ImportProblem::NoQrCode:
        return translatable("wireguard-tunnel-feature", "There is no QR code in this picture.");
    case ImportProblem::PictureTooLarge:
        return translatable("wireguard-tunnel-feature", "This picture is too large.");
    case ImportProblem::PreviewExpired:
        return translatable("wireguard-tunnel-feature",
                            "This review expired. Cancel and import the configuration again.");
    case ImportProblem::PolicyChanged:
        return translatable("local-network-rules-feature",
                            "This list changed. Review and save again.");
    case ImportProblem::Unsupported:
        return translatable("wireguard-tunnel-feature",
                            "This is not available in this version yet.");
    // These have the texts of the other pages that save.
    case ImportProblem::DiskFull:
    case ImportProblem::DiskNotWritable:
    case ImportProblem::RangeUsedTwice:
    case ImportProblem::Unavailable:
    case ImportProblem::Unexpected:
        return translatable("wireguard-tunnel-feature",
                            "Couldn’t import the WireGuard tunnel. Try again.");
    }
    Q_UNREACHABLE_RETURN(importMessage(ImportProblem::Unexpected));
}

} // namespace

QString importErrorText(const ImportError &error, const Catalog &catalog) {
    switch (error.problem) {
    case ImportProblem::InvalidSetting:
        return catalog.text(faultMessage(error.fault), {{u"setting"_s, error.setting}});
    case ImportProblem::DiskFull:
        return problemText(EditorProblem::DiskFull, catalog);
    case ImportProblem::DiskNotWritable:
        return problemText(EditorProblem::DiskNotWritable, catalog);
    case ImportProblem::RangeUsedTwice:
        return problemText(EditorProblem::RangeUsedTwice, catalog);
    default:
        return catalog.text(importMessage(error.problem));
    }
}

bool isDraftGone(const ImportError &error) {
    return error.problem == ImportProblem::PreviewExpired ||
           error.problem == ImportProblem::PolicyChanged;
}

QString importSaveErrorText(const ImportError &error, const Catalog &catalog) {
    if (isDraftGone(error))
        return catalog.text(importMessage(ImportProblem::PreviewExpired));
    switch (error.problem) {
    case ImportProblem::Unavailable:
        return problemText(EditorProblem::ServiceAway, catalog);
    case ImportProblem::InvalidInput:
    case ImportProblem::Unexpected:
        return problemText(EditorProblem::SaveFailed, catalog);
    default:
        return importErrorText(error, catalog);
    }
}

QString endpointText(const QString &host, uint port) {
    const bool needsBrackets = host.contains(u':') && !host.startsWith(u'[');
    return (needsBrackets ? u'[' + host + u']' : host) + u':' + QString::number(port);
}

QStringList ignoredSettings(const QList<IgnoredSetting> &ignored) {
    QStringList keys;
    for (const IgnoredSetting &setting : ignored)
        keys << setting.key;
    keys.removeDuplicates();
    return keys;
}

} // namespace krtek::networks
