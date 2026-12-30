// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/split-tunneling-page.h"

#include "home/home-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::desktop {

SplitTunnelingPage splitTunnelingPage(const SplitTunnelingState &state, const Catalog &catalog) {
    SplitTunnelingPage page{.title = home::splitTunnelingName,
                            .isSupported = state.isSupported,
                            .unsupportedText = catalog.text(
                                translatable("split-tunneling-view",
                                             "%(splitTunneling)s is not supported by your system."),
                                {{u"splitTunneling"_s, home::splitTunnelingName}})};
    if (!appRows(state).isEmpty())
        return page;
    page.isReading = !state.apps;
    if (!page.isReading && !state.search.isEmpty())
        page.notFound = catalog.styled(translatable("", "No result for <b>%(searchTerm)s</b>."),
                                       {{u"searchTerm"_s, state.search}});
    return page;
}

QList<AppRow> appRows(const SplitTunnelingState &state) {
    QList<AppRow> rows;
    for (const App &app : state.apps.value_or(QList<App>())) {
        if (!app.name.toLower().contains(state.search.toLower()))
            continue;
        rows << AppRow{
            .key = app.path,
            .name = app.name,
            .picture = app.iconPath.isEmpty() ? QUrl() : QUrl::fromLocalFile(app.iconPath),
            .hasWarning = app.warning != AppWarning::None,
            .isDimmed = !state.isSupported || app.warning == AppWarning::StartsElsewhere};
    }
    return rows;
}

AppNotice noticeBefore(const App &app, bool isSupported) {
    if (!isSupported)
        return AppNotice::NotSupported;
    switch (app.warning) {
    case AppWarning::MayRunAlready:
        return AppNotice::MayRunAlready;
    case AppWarning::StartsElsewhere:
        return AppNotice::CanNotBeExcluded;
    case AppWarning::None:
        break;
    }
    return AppNotice::None;
}

namespace {

QString noticeText(AppNotice notice, const QString &name, const Catalog &catalog) {
    const auto notStarted = [&catalog](const Message &advice) {
        return catalog.text(translatable("split-tunneling-view",
                                         "Unable to launch selection. %(detailedErrorMessage)s"),
                            {{u"detailedErrorMessage"_s, catalog.text(advice)}});
    };
    switch (notice) {
    case AppNotice::None:
        break;
    case AppNotice::MayRunAlready:
        return catalog.text(
            translatable("split-tunneling-view",
                         "If it’s already running, close %(applicationName)s before launching it "
                         "from here. Otherwise it might not be excluded from the VPN tunnel."),
            {{u"applicationName"_s, name}});
    case AppNotice::CanNotBeExcluded:
        return catalog.text(translatable("split-tunneling-view",
                                         "%(applicationName)s is problematic and can’t be "
                                         "excluded from the VPN tunnel."),
                            {{u"applicationName"_s, name}});
    case AppNotice::NotSupported:
        return catalog.text(translatable("split-tunneling-view",
                                         "To use %(splitTunneling)s, please change to a Linux "
                                         "kernel version that supports cgroup v1."),
                            {{u"splitTunneling"_s, home::splitTunnelingName}});
    case AppNotice::NotStarted:
        return notStarted(
            translatable("split-tunneling-view", "Please try again or send a problem report."));
    case AppNotice::NoCommand:
        return notStarted(translatable("split-tunneling-view", "Please send a problem report."));
    }
    return {};
}

QString noticeCloseText(AppNotice notice, const Catalog &catalog) {
    switch (notice) {
    case AppNotice::MayRunAlready:
        return catalog.text(translatable("", "Cancel"));
    case AppNotice::CanNotBeExcluded:
        return catalog.text(translatable("", "Back"));
    case AppNotice::NotSupported:
        return catalog.text(translatable("", "Got it!"));
    case AppNotice::None:
    case AppNotice::NotStarted:
    case AppNotice::NoCommand:
        break;
    }
    return catalog.text(translatable("", "Close"));
}

} // namespace

AppDialog appDialog(AppNotice notice, const QString &name, const Catalog &catalog) {
    using enum AppNotice;
    const bool isFailure = notice == NotStarted || notice == NoCommand;
    return {.text = noticeText(notice, name, catalog),
            .closeText = noticeCloseText(notice, catalog),
            .iconName = isFailure ? u"icon-alert-circle"_s : u"icon-info-circle"_s,
            .isProblem = isFailure || notice == CanNotBeExcluded,
            .offersStart = notice == MayRunAlready,
            .isInformation = notice == NotSupported};
}

} // namespace krtek::desktop
