package net.mullvad.mullvadvpn.lib.grpc

import arrow.core.Either
import arrow.core.left
import arrow.core.right
import com.squareup.wire.GrpcException
import com.squareup.wire.GrpcStatus
import mullvad_daemon.management_interface.HomeImportConfiguration
import mullvad_daemon.management_interface.HomeImportConfirm
import mullvad_daemon.management_interface.HomeImportDraft as WireHomeImportDraft
import mullvad_daemon.management_interface.HomeImportManual
import mullvad_daemon.management_interface.HomeImportPreview as WireHomeImportPreview
import mullvad_daemon.management_interface.HomeImportRefusal
import mullvad_daemon.management_interface.HomeImportRequest
import mullvad_daemon.management_interface.HomeImportResult
import mullvad_daemon.management_interface.HomeImportRoutes
import net.mullvad.mullvadvpn.lib.grpc.mapper.toWireSplitDnsPolicy
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import okio.ByteString.Companion.toByteString

internal fun HomeImportSource.toHomeImportRequest(): HomeImportRequest =
    when (this) {
        is HomeImportSource.Configuration ->
            HomeImportRequest(
                source =
                    HomeImportRequest.Source.Configuration(
                        HomeImportConfiguration(utf8 = bytes.toByteString())
                    )
            )
        is HomeImportSource.Manual ->
            HomeImportRequest(
                source =
                    HomeImportRequest.Source.Manual(
                        HomeImportManual(
                            private_key = local.privateKey,
                            addresses = local.addresses,
                            dns = local.dns,
                            mtu = local.mtu,
                            public_key = peer.publicKey,
                            preshared_key = peer.presharedKey,
                            allowed_ips = peer.allowedIps,
                            endpoint = peer.endpoint,
                            keepalive = peer.keepalive,
                        )
                    )
            )
    }

internal fun HomeImportDraft.toWireDraft() = WireHomeImportDraft(id = id)

internal fun HomeImportConfirmation.toHomeImportConfirm() =
    HomeImportConfirm(
        draft = draft.toWireDraft(),
        routes = routes?.let { HomeImportRoutes(it) },
        split_dns = splitDns?.toWireSplitDnsPolicy(),
    )

internal fun HomeImportResult.toHomeImportResult(): Either<HomeImportError, HomeImportPreview> =
    when (val result = result) {
        is HomeImportResult.Result.Draft -> result.value.toHomeImportPreview().right()
        is HomeImportResult.Result.Refusal -> result.value.toHomeImportError().left()
        null -> HomeImportError.Unexpected.left()
    }

internal fun HomeImportRefusal.toHomeImportError(): HomeImportError =
    when (reason) {
        HomeImportRefusal.Reason.TOO_LARGE -> HomeImportError.InputTooLarge
        HomeImportRefusal.Reason.DAMAGED -> HomeImportError.LinkDamaged
        HomeImportRefusal.Reason.NEWER_FORMAT -> HomeImportError.LinkFormatTooNew
        HomeImportRefusal.Reason.SUBSCRIPTION -> HomeImportError.SubscriptionLink
        HomeImportRefusal.Reason.ADMIN_LINK -> HomeImportError.AdminLink
        HomeImportRefusal.Reason.OTHER_PROTOCOL -> HomeImportError.UnsupportedProtocol
        HomeImportRefusal.Reason.AMBIGUOUS -> HomeImportError.SeveralConnections
        HomeImportRefusal.Reason.INCOMPLETE -> HomeImportError.NoClientConfiguration
        HomeImportRefusal.Reason.INVALID_FIELD ->
            if (field.isEmpty()) HomeImportError.InvalidInput
            else HomeImportError.InvalidSetting(field)
        // Wire also decodes a reason it does not know as this one.
        HomeImportRefusal.Reason.UNRECOGNIZED -> HomeImportError.InvalidInput
    }

internal fun WireHomeImportPreview.toHomeImportPreview() =
    HomeImportPreview(
        draft = HomeImportDraft(requireNotNull(draft).id),
        routedPrefixes = routed_prefixes,
        peer =
            HomeImportPreview.Peer(
                peer_allowed_ips,
                endpoint_host,
                endpoint_port,
                persistent_keepalive,
            ),
        network = HomeImportPreview.Network(addresses, mtu, dns_servers, dns_search),
        amneziaWg = amnezia_wg,
        ignored = ignored.map { HomeImportPreview.IgnoredDirective(it.section, it.key, it.line) },
    )

// Neither transport exceptions nor daemon messages are safe to expose or log with import input.
internal fun Throwable.toHomeImportError(): HomeImportError =
    when ((this as? GrpcException)?.grpcStatus) {
        GrpcStatus.INVALID_ARGUMENT -> HomeImportError.InvalidInput
        GrpcStatus.FAILED_PRECONDITION -> HomeImportError.PreviewExpired
        GrpcStatus.ABORTED -> HomeImportError.PolicyChanged
        GrpcStatus.UNAVAILABLE,
        GrpcStatus.DEADLINE_EXCEEDED -> HomeImportError.Unavailable
        else -> HomeImportError.Unexpected
    }
