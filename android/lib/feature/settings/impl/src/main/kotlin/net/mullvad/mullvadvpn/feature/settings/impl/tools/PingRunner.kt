package net.mullvad.mullvadvpn.feature.settings.impl.tools

import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver

internal sealed interface PingTarget {
    data class Ip(val address: String) : PingTarget

    data class Domain(val name: String) : PingTarget
}

enum class PingOutcome {
    REPLY,
    TIMEOUT,
    UNREACHABLE,
}

data class PingProbe(
    val outcome: PingOutcome,
    val sent: Boolean,
    val latencyMs: Double? = null,
)

internal data class PingSummary(
    val sent: Int,
    val received: Int,
    val loss: Int?,
    val averageMs: Double?,
)

internal fun validatePingTarget(input: String): PingTarget? {
    val ip = HomeDnsResolver.parse(input.trim())?.numericAddress
    return if (ip != null) PingTarget.Ip(ip) else validateDnsDomain(input)?.let(PingTarget::Domain)
}

private val PingLatency = Regex("\\btime[=<]\\s*(\\d+(?:\\.\\d+)?)\\s*ms")
private val PingSent = Regex("\\b1 packets? transmitted\\b")
private val PingUnreachable =
    Regex("unreachable|not permitted|no route|network is down", RegexOption.IGNORE_CASE)
private const val PERCENT = 100.0
private const val PROCESS_WAIT_SECONDS = 4L

internal fun parsePingProbeOutput(exitCode: Int, stdout: String, stderr: String): PingProbe {
    val latency = PingLatency.find(stdout)?.groupValues?.get(1)?.toDoubleOrNull()
    if (exitCode == 0 && latency != null) return PingProbe(PingOutcome.REPLY, true, latency)
    val sent = PingSent.containsMatchIn(stdout)
    val outcome =
        if (
            PingUnreachable.containsMatchIn(stdout) ||
                PingUnreachable.containsMatchIn(stderr) ||
                !sent
        )
            PingOutcome.UNREACHABLE
        else PingOutcome.TIMEOUT
    return PingProbe(outcome, sent)
}

internal fun summarizePingProbes(probes: List<PingProbe>): PingSummary {
    val sent = probes.count { it.sent }
    val replies = probes.mapNotNull { it.latencyMs }
    return PingSummary(
        sent = sent,
        received = replies.size,
        loss = sent.takeIf { it > 0 }?.let { (PERCENT * (it - replies.size) / it).roundToInt() },
        averageMs = replies.takeIf { it.isNotEmpty() }?.average(),
    )
}

internal suspend fun runPingProbe(ip: String, ioDispatcher: CoroutineDispatcher): PingProbe =
    withContext(ioDispatcher) {
        suspendCancellableCoroutine { continuation ->
            val process =
                try {
                    ProcessBuilder(pingCommand(ip, File("/system/bin/ping6").canExecute()))
                        .redirectErrorStream(true)
                        .apply { environment()["LC_ALL"] = "C" }
                        .start()
                } catch (_: IOException) {
                    continuation.resume(PingProbe(PingOutcome.UNREACHABLE, false))
                    return@suspendCancellableCoroutine
                }
            continuation.invokeOnCancellation { process.destroyForcibly() }
            try {
                val result =
                    if (process.waitFor(PROCESS_WAIT_SECONDS, TimeUnit.SECONDS)) {
                        val output = process.inputStream.bufferedReader().use { it.readText() }
                        parsePingProbeOutput(process.exitValue(), output, "")
                    } else PingProbe(PingOutcome.TIMEOUT, false)
                continuation.resume(result)
            } catch (_: IOException) {
                continuation.resume(PingProbe(PingOutcome.UNREACHABLE, false))
            } finally {
                process.destroyForcibly()
            }
        }
    }

internal fun pingCommand(address: String, hasPing6: Boolean): List<String> {
    val executable =
        when {
            ':' !in address -> listOf("/system/bin/ping")
            hasPing6 -> listOf("/system/bin/ping6")
            else -> listOf("/system/bin/ping", "-6")
        }
    return executable + listOf("-c", "1", "-W", "2", address)
}
