package net.mullvad.mullvadvpn.talpid

import android.net.InetAddresses
import android.os.Bundle
import android.os.SystemClock
import java.io.File
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject

/** Publishes correlation markers and synchronizes actions that must precede a probe. */
internal class HomeMatrixFixtureTest(
    files: File,
    private val token: String,
    private val report: (String, Any) -> Unit,
) {
    private val folder =
        File(files, "krtek-probes/home-$token").apply {
            check(parentFile?.let { it.isDirectory || it.mkdir() } == true)
            check(mkdir()) { "Home matrix challenge was reused" }
        }
    private var index = 0

    fun mark(phase: String, detail: JSONObject = JSONObject()) {
        publish(phase, detail, "home_matrix_marker")
    }

    fun control(action: String) = runBlocking {
        val ready = publish(action, JSONObject(), "home_matrix_control")
        val done = File(folder, "${ready.nameWithoutExtension}.done")
        withTimeout(45_000) { while (!done.isFile) delay(100) }
        check(done.readText() == ready.readText()) {
            "Fixture did not complete this exact action: $action"
        }
    }

    fun observeExit(phase: String, family: Int, probe: () -> Bundle): Bundle {
        val intent =
            JSONObject()
                .put("name", "ipv$family.$MULLVAD_CHECK_HOST")
                .put("family", family)
                .put("port", 443)
                .put("transport", "https")
                .put("path", "ordinary-mullvad")
        mark("$phase-start", intent)
        val result = probe()
        mark(
            "$phase-finish",
            intent
                .put("outcome", result.getString("outcome"))
                .put("uid", result.getInt("uid"))
                .put("http_status", result.getInt("http_status"))
                .put("exit_family", result.getInt("family"))
                .put("mullvad_exit_ip", result.getBoolean("mullvad_exit_ip")),
        )
        return result
    }

    fun withControl(start: String, restore: String, block: () -> Unit) {
        AutoCloseable { control(restore) }
            .use {
                control(start)
                block()
            }
    }

    fun observe(phase: String, intent: JSONObject, probe: () -> Bundle): Bundle {
        mark("$phase-start", intent)
        val result = probe()
        mark(
            "$phase-finish",
            JSONObject(intent.toString())
                .put("outcome", result.getString("outcome"))
                .put("socket_operation", result.getString("socket_operation"))
                .put("errno", result.getInt("errno"))
                .put("local_port", result.getInt("local_port"))
                .apply {
                    if (result.containsKey("icmp_type")) {
                        put("icmp_type", result.getInt("icmp_type"))
                        put("icmp_code", result.getInt("icmp_code"))
                        put("mtu", result.getInt("mtu"))
                    }
                },
        )
        return result
    }

    private fun publish(phase: String, detail: JSONObject, marker: String): File {
        val stem = "${index++}-$phase"
        val ready = File(folder, "$stem.json")
        val request =
            JSONObject()
                .put("token", token)
                .put("phase", phase)
                .put("elapsed_ns", SystemClock.elapsedRealtimeNanos())
                .put("detail", detail)
                .toString()
        val scratch = File(folder, "$stem.tmp").apply { writeText(request) }
        check(scratch.renameTo(ready))
        report(marker, ready.absolutePath)
        return ready
    }
}

internal class HomeMatrixInputsTest(private val args: Bundle) {
    val mullvad = switch("mullvad")
    val lockdown = switch("lockdown")
    val witnessInvertedOff =
        args.getString("home_witness_inverted_off")?.let {
            require(it == "on" && !mullvad && lockdown)
            true
        } ?: false
    val family = required("family").toInt().also { require(it == 4 || it == 6) }
    val managedDnsAlias: String = managedDnsAlias(args.getString("home_colliding_resolver"))
    val familyBytes = if (family == 4) 4 else 16
    val endpoints = mapOf(4 to address("home_peer4", 4), 6 to address("home_peer6", 6))
    val ordinary = address("home_ordinary$family", family)
    val systemResolver = address("home_capture_dns$family", family)
    val homeAnswer = address("home_dns_answer", 4)
    val localAnswer = address("home_local_dns_answer", 4)
    val ordinaryAnswer = if (mullvad) null else address("home_ordinary_dns_answer", 4)
    val ordinarySuffix = if (mullvad) MULLVAD_CHECK_HOST else required("home_ordinary_suffix")

    init {
        require(
            args.getString("krtek_expect_tunnel") == if (mullvad) "Connected" else "Disconnected"
        )
        require(args.getString("krtek_expect_lockdown") == if (lockdown) "1" else "0")
        require(homeAnswer != localAnswer && ordinaryAnswer !in setOf(homeAnswer, localAnswer))
    }

    private fun switch(key: String): Boolean =
        when (required(key)) {
            "on" -> true
            "off" -> false
            else -> error("Invalid matrix switch: $key")
        }

    private fun managedDnsAlias(collision: String?): String {
        if (collision == null) return "198.18.0.53"
        require(
            collision == "198.18.0.53" && !mullvad && lockdown && witnessInvertedOff && family == 4
        )
        return "198.18.0.54"
    }

    private fun required(key: String): String =
        checkNotNull(args.getString(key)) {
            "Missing Home matrix argument: $key"
        }

    private fun address(key: String, family: Int): String =
        required(key).also {
            val address = InetAddresses.parseNumericAddress(it)
            check(address.address.size == if (family == 4) 4 else 16)
        }
}

internal const val MULLVAD_CHECK_HOST = "am.i.mullvad.net"
