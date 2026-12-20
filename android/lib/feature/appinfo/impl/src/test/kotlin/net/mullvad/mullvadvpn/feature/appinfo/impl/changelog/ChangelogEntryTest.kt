package net.mullvad.mullvadvpn.feature.appinfo.impl.changelog

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class ChangelogEntryTest {
    @Test
    fun `should split a short title from its description`() {
        assertEquals(
            ChangelogEntry("Network tools", "Run a DNS check."),
            parseChangelogEntry(" Network tools:  Run a DNS check. "),
        )
    }

    @Test
    fun `should preserve colons after the title separator`() {
        val body = "See https://example.org:8443/help for a check: retry if it fails."
        assertEquals(
            ChangelogEntry("Network tools", body),
            parseChangelogEntry("Network tools: $body"),
        )
    }

    @Test
    fun `should keep an entry whole when there is no concise title`() {
        val entries =
            listOf(
                "An untitled change.",
                "See https://example.org/help",
                "See https://example.org/help: updated instructions.",
                "This sentence is too long to be a heading: keep it together.",
                "A title\non two lines: keep it together.",
            )

        entries.forEach { assertEquals(ChangelogEntry(null, it), parseChangelogEntry(it)) }
    }

    @Test
    fun `should keep blank entries and missing title or description as plain text`() {
        val entries = listOf("", " \t ", " : Description.", "Title:  ")

        entries.forEach { assertEquals(ChangelogEntry(null, it), parseChangelogEntry(it)) }
    }
}
