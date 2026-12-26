package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.w3c.dom.Element

/** The text of the English resource file, as Android would show it. */
internal fun englishText(id: Int): String {
    val name = R.string::class.java.fields.single { it.getInt(null) == id }.name
    val strings =
        DocumentBuilderFactory.newInstance()
            .newDocumentBuilder()
            .parse(File("src/main/res/values/home_tunnel.xml"))
            .getElementsByTagName("string")
    return (0 until strings.length)
        .map { strings.item(it) as Element }
        .single { it.getAttribute("name") == name }
        .textContent
        .replace(Regex("\\s+"), " ")
        .replace("\\'", "'")
}
