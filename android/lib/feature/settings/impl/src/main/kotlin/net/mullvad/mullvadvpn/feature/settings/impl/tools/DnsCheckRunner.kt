package net.mullvad.mullvadvpn.feature.settings.impl.tools

import java.net.IDN
import java.util.Locale
import net.mullvad.mullvadvpn.lib.model.DnsCheckAnswer
import net.mullvad.mullvadvpn.lib.model.DnsCheckOutcome
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver

private val DomainLabel = Regex("[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
private const val MAX_DOMAIN_LENGTH = 253

internal fun validateDnsDomain(input: String): String? {
    val text = input.trim()
    if (HomeDnsResolver.parse(text.removeSuffix(".")) != null) return null
    return runCatching { IDN.toASCII(text, IDN.USE_STD3_ASCII_RULES) }
        .getOrNull()
        ?.lowercase(Locale.ROOT)
        ?.removeSuffix(".")
        ?.takeIf { it.length <= MAX_DOMAIN_LENGTH && it.split('.').all(DomainLabel::matches) }
}

internal fun resolvePingAddress(answers: List<DnsCheckAnswer>): String? =
    answers
        .asSequence()
        .filter { it.outcome == DnsCheckOutcome.RESPONSE && it.responseCode == 0 }
        .flatMap { it.addresses.asSequence() }
        .mapNotNull { HomeDnsResolver.parse(it)?.numericAddress }
        .firstOrNull()
