// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/tunnel-error-texts.h"

#include "home/home-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::home {
namespace {

// Windows gives this code when the network parts of VMware are in the way.
constexpr int vmwareProblem = 4319;

QString authFailureText(tunnel::AuthFailure failure, const Catalog &catalog) {
    switch (failure) {
    case tunnel::AuthFailure::InvalidAccount:
        return catalog.text(translatable("auth-failure",
                                         "You are logged in with an invalid account number. Please "
                                         "log out and try another one."));
    case tunnel::AuthFailure::ExpiredAccount:
        return catalog.text(
            translatable("auth-failure", "Blocking internet: account is out of time"));
    case tunnel::AuthFailure::TooManyConnections:
        return catalog.text(translatable("auth-failure",
                                         "Too many simultaneous connections on this account. "
                                         "Disconnect another device or try connecting again "
                                         "shortly."));
    case tunnel::AuthFailure::Unknown:
        return catalog.text(translatable(
            "auth-failure", "Unable to authenticate account. You can report this on GitHub."));
    }
    Q_UNREACHABLE_RETURN({});
}

QString startFailureText(const Catalog &catalog) {
    return catalog.text(translatable(
        "notifications", "Unable to start tunnel connection. You can report this on GitHub."));
}

QString parameterErrorText(tunnel::ParameterError error, const Catalog &catalog) {
    switch (error) {
    case tunnel::ParameterError::NoMatchingRelay:
    case tunnel::ParameterError::NoMatchingBridgeRelay:
        return catalog.text(translatable("notifications",
                                         "No servers match your settings, try changing server or "
                                         "other settings."));
    case tunnel::ParameterError::CustomTunnelHostResolution:
        return catalog.text(translatable("notifications",
                                         "Unable to resolve host of custom tunnel. Try changing "
                                         "your settings."));
    case tunnel::ParameterError::Ipv4Unavailable:
        return catalog.text(translatable("notifications",
                                         "IPv4 is not available, please try changing Device IP "
                                         "version setting."));
    case tunnel::ParameterError::Ipv6Unavailable:
        return catalog.text(translatable("notifications",
                                         "IPv6 is not available, please try changing Device IP "
                                         "version setting."));
    case tunnel::ParameterError::Unknown:
        return startFailureText(catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

QString leakText(const tunnel::ErrorDetails &error, const Catalog &catalog) {
    if (error.cause == tunnel::ErrorCause::SetFirewallPolicyError)
        return catalog.text(translatable("notifications",
                                         "Unable to block all network traffic. Try updating your "
                                         "kernel or report this on GitHub."));
    return catalog.text(translatable("notifications",
                                     "Unable to block all network traffic. Try troubleshooting or "
                                     "report this on GitHub."));
}

bool isVmwareProblem(const tunnel::ErrorDetails &error) {
    return error.cause == tunnel::ErrorCause::CreateTunnelDeviceError &&
           error.osError == vmwareProblem;
}

} // namespace

QString tunnelErrorText(const tunnel::ErrorDetails &error, const Catalog &catalog) {
    if (error.blockingError)
        return leakText(error, catalog);
    switch (error.cause) {
    case tunnel::ErrorCause::AuthFailed:
        return authFailureText(error.authFailure, catalog);
    case tunnel::ErrorCause::Ipv6Unavailable:
        return catalog.text(translatable("notifications",
                                         "Could not configure IPv6. Disable it in the app or "
                                         "enable it on your device."));
    case tunnel::ErrorCause::SetFirewallPolicyError:
        return catalog.text(translatable(
            "notifications", "Unable to apply firewall rules. Try updating your kernel."));
    case tunnel::ErrorCause::SetDnsError:
        return catalog.text(translatable(
            "notifications", "Unable to set system DNS server. You can report this on GitHub."));
    case tunnel::ErrorCause::CreateTunnelDeviceError:
        if (isVmwareProblem(error))
            return catalog.text(translatable("notifications",
                                             "Unable to start tunnel connection. This could be "
                                             "because of conflicts with VMware, please "
                                             "troubleshoot."));
        return startFailureText(catalog);
    case tunnel::ErrorCause::StartTunnelError:
    case tunnel::ErrorCause::Unknown:
        return startFailureText(catalog);
    case tunnel::ErrorCause::TunnelParameterError:
        return parameterErrorText(error.parameterError, catalog);
    case tunnel::ErrorCause::IsOffline:
        return catalog.text(translatable("notifications",
                                         "Your device is offline. The tunnel will automatically "
                                         "connect once your device is back online."));
    case tunnel::ErrorCause::NeedFullDiskPermissions:
        return catalog.text(translatable("notifications", "Failed to enable split tunneling."));
    case tunnel::ErrorCause::SplitTunnelError:
        return catalog.text(translatable("notifications",
                                         "Failed to start %(splitTunneling)s. To unblock network "
                                         "traffic, disable %(splitTunneling)s."),
                            {{u"splitTunneling"_s, splitTunnelingName.toLower()}});
    }
    Q_UNREACHABLE_RETURN({});
}

QString tunnelErrorText(const tunnel::ErrorDetails &error, bool hasExcludedApps,
                        const Catalog &catalog) {
    const QString text = tunnelErrorText(error, catalog);
    const bool namesApps = hasExcludedApps && !error.blockingError &&
                           error.cause != tunnel::ErrorCause::SplitTunnelError;
    return namesApps ? text + u' ' + excludedAppsText(catalog) : text;
}

QString excludedAppsText(const Catalog &catalog) {
    return catalog.text(translatable("notifications",
                                     "The apps excluded with %(splitTunneling)s might not work "
                                     "properly right now."),
                        {{u"splitTunneling"_s, splitTunnelingName.toLower()}});
}

std::optional<Troubleshooting> troubleshootingFor(const tunnel::ErrorDetails &error,
                                                  const Catalog &catalog) {
    if (error.cause == tunnel::ErrorCause::SetFirewallPolicyError)
        return Troubleshooting{
            .details = catalog.text(
                translatable("troubleshoot", "This might be caused by an outdated kernel.")),
            .steps = {catalog.text(translatable("troubleshoot", "Update your kernel.")),
                      catalog.text(
                          translatable("troubleshoot", "Make sure you have NF tables support."))}};
    if (error.cause == tunnel::ErrorCause::SetDnsError)
        return Troubleshooting{
            .details = catalog.text(translatable("troubleshoot",
                                                 "This error can happen when something other than "
                                                 "Krtek is actively updating the DNS.")),
            .steps = {}};
    if (isVmwareProblem(error))
        return Troubleshooting{
            .details = catalog.text(translatable(
                "troubleshoot",
                "Unable to start tunnel connection because of a failure when creating the tunnel "
                "device. This is often caused by conflicts with the VMware Bridge Protocol.")),
            .steps = {catalog.text(translatable("troubleshoot", "Try to reinstall VMware.")),
                      catalog.text(translatable("troubleshoot", "Try to uninstall VMware."))}};
    return {};
}

} // namespace krtek::home
