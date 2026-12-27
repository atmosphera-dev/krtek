package net.mullvad.mullvadvpn.lib.model

const val MAX_HOME_IMPORT_BYTES = 64 * 1024

sealed interface HomeImportSource {
    /** The caller owns these UTF-8 bytes and may clear them once preview returns. */
    class Configuration(val bytes: ByteArray) : HomeImportSource {
        override fun toString() = "HomeImportSource.Configuration(redacted)"
    }

    class Manual(val local: Local, val peer: Peer) : HomeImportSource {
        override fun toString() = "HomeImportSource.Manual(redacted)"

        class Local(
            val privateKey: String,
            val addresses: String,
            val dns: String = "",
            val mtu: String = "",
        ) {
            override fun toString() = "HomeImportSource.Manual.Local(redacted)"
        }

        class Peer(
            val publicKey: String,
            val allowedIps: String,
            val endpoint: String,
            val presharedKey: String = "",
            val keepalive: String = "",
        ) {
            override fun toString() = "HomeImportSource.Manual.Peer(redacted)"
        }
    }
}

data class HomeImportDraft(val id: String) {
    override fun toString() = "HomeImportDraft(redacted)"
}

/** A missing [routes] accepts the preview; an empty list explicitly clears routes. */
data class HomeImportConfirmation(
    val draft: HomeImportDraft,
    val routes: List<String>? = null,
    val splitDns: SplitDnsPolicy? = null,
) {
    override fun toString() = "HomeImportConfirmation(redacted)"
}

data class HomeImportPreview(
    val draft: HomeImportDraft,
    val routedPrefixes: List<String>,
    val peer: Peer,
    val network: Network,
    val amneziaWg: Boolean,
    val ignored: List<IgnoredDirective>,
) {
    data class Peer(
        val allowedIps: List<String>,
        val endpointHost: String,
        val endpointPort: Int,
        val persistentKeepalive: Int?,
    )

    data class Network(
        val addresses: List<String>,
        val mtu: Int?,
        val dnsServers: List<String>,
        val dnsSearch: List<String>,
    )

    data class IgnoredDirective(val section: String, val key: String, val line: Int)
}

sealed interface HomeImportError {
    data object InvalidInput : HomeImportError

    /** [name] is the fixed name of a setting, never anything from the input. */
    data class InvalidSetting(val name: String) : HomeImportError

    data object InputTooLarge : HomeImportError

    data object DocumentUnreadable : HomeImportError

    data object LinkDamaged : HomeImportError

    data object LinkFormatTooNew : HomeImportError

    data object SubscriptionLink : HomeImportError

    data object AdminLink : HomeImportError

    data object UnsupportedProtocol : HomeImportError

    data object SeveralConnections : HomeImportError

    data object NoClientConfiguration : HomeImportError

    data object PreviewExpired : HomeImportError

    data object PolicyChanged : HomeImportError

    data object Unavailable : HomeImportError

    data object Unexpected : HomeImportError
}
