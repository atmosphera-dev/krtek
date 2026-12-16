package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import android.content.ContentResolver
import android.net.Uri
import java.io.InputStream
import java.io.OutputStream

internal class DecoyDocuments(private val resolver: ContentResolver) {
    fun <T> read(uri: Uri, reader: (InputStream) -> T): T =
        checkNotNull(resolver.openInputStream(uri)).use(reader)

    fun write(uri: Uri, writer: (OutputStream) -> Unit) {
        checkNotNull(resolver.openOutputStream(uri, "wt")).use(writer)
    }
}
