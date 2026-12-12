package net.mullvad.mullvadvpn.talpid

import android.net.InetAddresses
import android.os.Bundle
import android.system.OsConstants
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.net.InetAddress
import java.util.UUID
import org.json.JSONObject

internal class HomeMatrixProbesTest(
    private val consumer: LocalNetworkDeliveryInstrumentedTest.Consumer,
    private val fixture: HomeMatrixFixtureTest,
    private val row: HomeMatrixInputsTest,
    private val activeVpnDnsServers: () -> List<InetAddress>?,
) {
    fun home(phase: String, family: Int = row.family, path: String = "home") =
        echo(phase, row.endpoints.getValue(family), path)

    fun ordinary(phase: String, allowed: Boolean) {
        if (!row.mullvad || !allowed) {
            echo(phase, row.ordinary, if (allowed) "ordinary" else "blocked")
            return
        }
        val result =
            fixture.observeExit(phase, row.family) {
                consumer.request(
                    Bundle().apply {
                        putString("transport", "home-matrix-exit-check")
                        putInt("family", row.family)
                    }
                )
            }
        check(result.getString("outcome") == "exit-check")
        check(result.getInt("http_status") == 200 && result.getBoolean("mullvad_exit_ip"))
        check(result.getInt("family") == row.family)
    }

    fun pmtu(mtu: Int) {
        val address = row.endpoints.getValue(row.family)
        val headers = if (row.family == 4) IPV4_UDP_HEADERS else IPV6_UDP_HEADERS
        val limit = mtu - headers
        echo("pmtu-below", address, "home", limit - 1)
        fixture.control("observe-pmtu-tun")
        val error = echo("pmtu-over", address, "icmp-too-big", limit + 1)
        check(error.getString("socket_operation") == "receive") {
            "Oversized PMTU probe did not reach the receive step"
        }
        check(error.getInt("errno") == OsConstants.EMSGSIZE)
        check(error.getInt("icmp_type", -1) == if (row.family == 4) 3 else 2)
        check(error.getInt("icmp_code", -1) == if (row.family == 4) 4 else 0)
        val advertised = error.getInt("mtu")
        check(advertised == mtu)
        echo("pmtu-retry", address, "home", advertised - headers)
    }

    fun dns(
        phase: String,
        suffix: String,
        path: String,
        tcp: Boolean = false,
        managedHome: Boolean = true,
    ) {
        dns(phase, HomeMatrixQueryTest(suffix), path, tcp, managedHome)
    }

    fun mullvadDns(phase: String, tcp: Boolean) {
        dns("$phase-a", HomeMatrixQueryTest.publicCheck(), "ordinary-mullvad", tcp)
        dns("$phase-aaaa", HomeMatrixQueryTest.publicCheck(ipv6 = true), "ordinary-mullvad", tcp)
    }

    fun truncated(suffix: String) {
        val query = HomeMatrixQueryTest(suffix, truncated = true)
        dns("dns-truncated-udp", query, "home-udp-tcp", tcp = false)
    }

    private fun dns(
        phase: String,
        query: HomeMatrixQueryTest,
        path: String,
        tcp: Boolean,
        managedHome: Boolean = true,
    ) {
        // The Android-facing endpoint is always IPv4 with managed Home. The
        // row family still selects the real Home/Local peer and its wire proof.
        val alias = InetAddresses.parseNumericAddress(row.managedDnsAlias)
        val addresses = checkNotNull(activeVpnDnsServers())
        val resolver =
            if (managedHome) {
                check(addresses == listOf(alias)) {
                    "Unexpected managed Home DNS endpoint at $phase"
                }
                alias
            } else {
                check(alias !in addresses) { "Managed endpoint survived disabled Home at $phase" }
                checkNotNull(addresses.firstOrNull { it.address.size == row.familyBytes }).also {
                    check(
                        row.mullvad || it == InetAddresses.parseNumericAddress(row.systemResolver)
                    )
                }
            }
        val result =
            probe(
                phase,
                JSONObject()
                    .put("destination", checkNotNull(resolver.hostAddress))
                    .put("name", query.name)
                    .put("id", query.id)
                    .put("qtype", query.type)
                    .put("port", DNS_PORT)
                    .put("path", path),
                query.wire,
                tcp,
            )
        val reply = result.getByteArray("reply")
        when (path) {
            "home",
            "home-udp-tcp" -> query.assertAnswer(checkNotNull(reply), row.homeAnswer)
            "local" -> query.assertAnswer(checkNotNull(reply), row.localAnswer)
            "ordinary" -> query.assertAnswer(checkNotNull(reply), checkNotNull(row.ordinaryAnswer))
            "ordinary-mullvad" -> query.assertPublicAnswer(checkNotNull(reply))
            "servfail" -> query.assertServfail(checkNotNull(reply))
            "blocked" -> {
                if (reply == null) check(result.getString("outcome") == "blocked")
                else query.assertServfail(reply)
            }
            else -> error("Unknown matrix DNS path")
        }
    }

    private fun echo(
        phase: String,
        address: String,
        path: String,
        size: Int = ECHO_LENGTH,
    ): Bundle {
        val nonce = "home-${UUID.randomUUID()}"
        val pattern = nonce.toByteArray(Charsets.US_ASCII)
        check(size >= pattern.size && size < MAX_WIRE)
        val payload = ByteArray(size) { pattern[it % pattern.size] }
        val result =
            probe(
                phase,
                JSONObject()
                    .put("destination", address)
                    .put("nonce", nonce)
                    .put("size", size)
                    .put("port", ECHO_PORT)
                    .put("path", path),
                payload,
                tcp = false,
            )
        if (path == "blocked" || path == "icmp-too-big") {
            check(result.getString("outcome") == "blocked") { "Unexpected reply for $phase" }
        } else {
            check(payload.contentEquals(result.getByteArray("reply"))) {
                "No exact reply for $phase"
            }
        }
        return result
    }

    private fun probe(
        phase: String,
        intent: JSONObject,
        payload: ByteArray,
        tcp: Boolean,
    ): Bundle {
        intent.put("transport", if (tcp) "tcp" else "udp")
        return fixture.observe(phase, intent) {
            consumer.request(
                Bundle().apply {
                    putString("transport", if (tcp) "home-matrix-dns-tcp" else "home-matrix-udp")
                    putString("destination", intent.getString("destination"))
                    putInt("port", intent.getInt("port"))
                    putByteArray("payload", payload)
                    putBoolean("read_pmtu_error", intent.getString("path") == "icmp-too-big")
                }
            )
        }
    }

    private companion object {
        const val IPV4_UDP_HEADERS = 28
        const val IPV6_UDP_HEADERS = 48
        const val DNS_PORT = 53
        const val ECHO_PORT = 18081
        const val ECHO_LENGTH = 64
        const val MAX_WIRE = 4096
    }
}

private class HomeMatrixQueryTest private constructor(val name: String, val type: Int) {
    constructor(
        suffix: String,
        truncated: Boolean = false,
    ) : this(
        "${if (truncated) 't' else 'm'}${UUID.randomUUID().toString().replace("-", "")}.$suffix"
            .trimEnd('.'),
        A,
    )

    private val nonce = UUID.randomUUID()
    val id = nonce.leastSignificantBits.toInt() and WORD_MASK
    val wire =
        ByteArrayOutputStream()
            .apply {
                DataOutputStream(this).use { out ->
                    out.writeShort(id)
                    out.writeShort(RD)
                    out.writeShort(1)
                    repeat(3) { out.writeShort(0) }
                    name.split('.').forEach { label ->
                        check(LABEL.matches(label))
                        out.writeByte(label.length)
                        out.writeBytes(label)
                    }
                    out.writeByte(0)
                    out.writeShort(type)
                    out.writeShort(1) // IN
                }
            }
            .toByteArray()
            .also { check(it.size <= 271) }

    fun assertAnswer(reply: ByteArray, address: String) {
        checkEnvelope(reply, expectedFlags = 0, answers = 1)
        // The fixture uses a question-name pointer and no authority/additional section.
        val start = wire.size
        check(reply.size == start + A_RECORD_BYTES)
        check(reply.word(start) == QUESTION_POINTER)
        check(reply.word(start + 2) == 1 && reply.word(start + 4) == 1)
        check(reply.word(start + 10) == 4)
        check(
            reply
                .copyOfRange(start + 12, reply.size)
                .contentEquals(InetAddresses.parseNumericAddress(address).address)
        )
    }

    fun assertServfail(reply: ByteArray) {
        checkEnvelope(reply, expectedFlags = SERVFAIL, answers = 0)
        check(reply.size == wire.size)
    }

    fun assertPublicAnswer(reply: ByteArray) {
        val answers = reply.word(6)
        check(answers > 0)
        checkQuestion(reply, expectedFlags = 0, answers = answers)
        var offset = wire.size
        var addressFound = false
        repeat(answers) {
            offset = reply.skipAnswerName(offset)
            val recordType = reply.word(offset)
            val recordClass = reply.word(offset + 2)
            val dataLength = reply.word(offset + 8)
            offset += 10 + dataLength
            check(offset <= reply.size)
            addressFound =
                addressFound ||
                    (recordType == type &&
                        recordClass == 1 &&
                        dataLength == if (type == A) 4 else 16)
        }
        check(addressFound) { "No IN address of the requested type for $name" }
    }

    private fun ByteArray.skipAnswerName(start: Int): Int {
        var offset = start
        while (true) {
            val size = this[offset++].toInt() and BYTE_MASK
            when {
                size == 0 -> return offset
                size <= 63 -> offset += size
                size >= 192 -> {
                    val pointerStart = offset - 1
                    val target = word(pointerStart) and COMPRESSION_OFFSET_MASK
                    check(target in HEADER until pointerStart)
                    return offset + 1
                }
                else -> error("Invalid DNS answer name")
            }
        }
    }

    private fun checkEnvelope(reply: ByteArray, expectedFlags: Int, answers: Int) {
        checkQuestion(reply, expectedFlags, answers)
        check(reply.word(8) == 0 && reply.word(10) == 0)
    }

    private fun checkQuestion(reply: ByteArray, expectedFlags: Int, answers: Int) {
        check(reply.size >= wire.size && reply.word(0) == id)
        val flags = reply.word(2)
        check((flags and REPLY_MASK) == (QR or expectedFlags))
        check(reply.word(4) == 1 && reply.word(6) == answers)
        check(
            reply.copyOfRange(HEADER, wire.size).contentEquals(wire.copyOfRange(HEADER, wire.size))
        )
    }

    private fun ByteArray.word(offset: Int): Int =
        ((this[offset].toInt() and BYTE_MASK) shl 8) or (this[offset + 1].toInt() and BYTE_MASK)

    companion object {
        fun publicCheck(ipv6: Boolean = false) =
            if (ipv6) HomeMatrixQueryTest("ipv6.$MULLVAD_CHECK_HOST", AAAA)
            else HomeMatrixQueryTest(MULLVAD_CHECK_HOST, A)

        private const val A = 1
        private const val AAAA = 28
        const val HEADER = 12
        const val BYTE_MASK = 0xff
        const val WORD_MASK = 0xffff
        const val RD = 0x0100
        const val QR = 0x8000
        const val SERVFAIL = 2
        const val REPLY_MASK = 0xfa0f
        const val COMPRESSION_OFFSET_MASK = 0x3fff
        const val QUESTION_POINTER = 0xc00c
        const val A_RECORD_BYTES = 16
        val LABEL = Regex("[a-zA-Z0-9-]{1,63}")
    }
}
