package net.mullvad.mullvadvpn.talpid

import android.app.Activity
import android.app.Instrumentation
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.v2.runEmptyComposeUiTest
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import java.util.concurrent.LinkedBlockingQueue
import net.mullvad.mullvadvpn.app.MainActivity
import net.mullvad.mullvadvpn.feature.appicon.impl.decoy.NotesDatabase
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscation
import net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation.AppObfuscationRepository
import net.mullvad.mullvadvpn.lib.model.PackageName
import net.mullvad.mullvadvpn.lib.ui.resource.R
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

@OptIn(ExperimentalTestApi::class)
class NotesDecoyInstrumentedTest {
    @Test
    fun allNotesKeepsDraftWhenSqliteRejectsSave() = notesActionKeepsDraft(R.string.decoy_all_notes)

    @Test
    fun editorExportKeepsDraftWhenSqliteRejectsSave() = notesActionKeepsDraft(R.string.decoy_export)

    private fun notesActionKeepsDraft(actionLabel: Int) = runEmptyComposeUiTest {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val packageManager = context.packageManager
        val repository = AppObfuscationRepository(packageManager, PackageName(context.packageName))
        val original = repository.currentAppObfuscation.value
        val aliasSettings =
            AppObfuscation.entries
                .map { ComponentName(context.packageName, it.className) }
                .associateWith(packageManager::getComponentEnabledSetting)
        val launcher =
            Intent(Intent.ACTION_MAIN).apply {
                component = ComponentName(context.packageName, AppObfuscation.NOTES.className)
                addCategory(Intent.CATEGORY_LAUNCHER)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }

        try {
            instrumentation.runOnMainSync { repository.setAppObfuscation(AppObfuscation.NOTES) }
            NotesDatabase(context).use { database ->
                withRejectedNote(database) { noteId, allowWrite ->
                    ActivityScenario.launch<MainActivity>(launcher).use {
                        verifyRejectedAction(
                            instrumentation,
                            database,
                            noteId,
                            actionLabel,
                            allowWrite,
                        )
                    }
                }
            }
        } finally {
            instrumentation.runOnMainSync {
                try {
                    repository.setAppObfuscation(original)
                } finally {
                    aliasSettings.forEach { (alias, state) ->
                        packageManager.setComponentEnabledSetting(
                            alias,
                            state,
                            PackageManager.DONT_KILL_APP,
                        )
                    }
                }
            }
        }
    }

    private fun withRejectedNote(database: NotesDatabase, test: (Long, () -> Unit) -> Unit) {
        val sqlite = database.writableDatabase
        val originalActive =
            sqlite.rawQuery("SELECT id FROM notes WHERE active = 1", null).use {
                if (it.moveToFirst()) it.getLong(0) else null
            }
        val noteId = database.create(System.currentTimeMillis())
        try {
            database.save(noteId, SAVED_TEXT, System.currentTimeMillis())
            val trigger = "pr39_reject_note_${UUID.randomUUID().toString().replace("-", "")}"
            sqlite.execSQL(
                """
                CREATE TRIGGER $trigger BEFORE UPDATE OF text ON notes
                WHEN OLD.id = $noteId
                BEGIN
                    SELECT RAISE(ABORT, 'Reject fixture note text');
                END
                """
                    .trimIndent()
            )
            try {
                test(noteId) { sqlite.execSQL("DROP TRIGGER $trigger") }
            } finally {
                sqlite.execSQL("DROP TRIGGER IF EXISTS $trigger")
            }
        } finally {
            try {
                database.delete(noteId)
            } finally {
                originalActive?.let(database::activate)
            }
        }
    }

    private fun ComposeUiTest.verifyRejectedAction(
        instrumentation: Instrumentation,
        database: NotesDatabase,
        noteId: Long,
        actionLabel: Int,
        allowWrite: () -> Unit,
    ) {
        val context = instrumentation.targetContext
        val action = context.getString(actionLabel)
        val newNote = hasText(context.getString(R.string.decoy_new_note))
        val error = hasText(context.getString(R.string.decoy_notes_error))
        val draft = "Edited text SQLite refuses to save"
        val editor = hasSetTextAction()
        awaitNode(editor, useUnmergedTree = true)
        onNodeWithText(context.getString(R.string.decoy_all_notes)).assertIsDisplayed()
        val field = onNode(editor, useUnmergedTree = true)
        field.assertEditorText(SAVED_TEXT)
        assertEditorTraversal(instrumentation, field)
        field.performTextReplacement(draft)
        awaitNode(error)
        onNode(error).assertIsDisplayed()

        val outgoing = LinkedBlockingQueue<Intent>()
        val monitor =
            object : Instrumentation.ActivityMonitor() {
                override fun onStartActivity(intent: Intent): Instrumentation.ActivityResult {
                    outgoing.add(Intent(intent))
                    return Instrumentation.ActivityResult(Activity.RESULT_CANCELED, null)
                }
            }
        instrumentation.addMonitor(monitor)
        try {
            val button = hasText(action) and hasClickAction()
            onNode(button).assertIsDisplayed().performClick()
            waitUntil(timeoutMillis = 15_000) {
                outgoing.isNotEmpty() ||
                    onAllNodes(newNote).fetchSemanticsNodes().isNotEmpty() ||
                    onAllNodes(button and isEnabled()).fetchSemanticsNodes().size == 1
            }
            assertNull(outgoing.peek(), "$action requested an external activity")
            try {
                field.assertEditorText(draft)
                onNode(error).assertIsDisplayed()
            } catch (error: AssertionError) {
                throw AssertionError("$action lost the editor or draft after a failed save", error)
            }
            val rejected = database.list().single { it.id == noteId }
            assertEquals(SAVED_TEXT, rejected.text)
            assertTrue(rejected.active, "$action deactivated the note after a failed save")

            // A retry must persist the same draft, even if the first close was still in flight
            // when we checked that the editor remained visible.
            allowWrite()
            onNode(button).assertIsDisplayed().performClick()
            if (actionLabel == R.string.decoy_export) {
                waitUntil(timeoutMillis = 15_000) { outgoing.isNotEmpty() }
                assertEquals(Intent.ACTION_CREATE_DOCUMENT, outgoing.remove().action)
            } else {
                awaitNode(newNote)
                onNode(newNote).assertIsDisplayed()
            }
            assertEquals(
                draft,
                database.list().single { it.id == noteId }.text,
                "$action lost the draft instead of persisting it on retry",
            )
        } finally {
            instrumentation.removeMonitor(monitor)
        }
    }

    private fun ComposeUiTest.assertEditorTraversal(
        instrumentation: Instrumentation,
        field: SemanticsNodeInteraction,
    ) {
        field.performClick()
        val automation = instrumentation.uiAutomation
        var focused: AccessibilityNodeInfo? = null
        waitUntil(timeoutMillis = 15_000) {
            focused = automation.rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
            focused?.isEditable == true
        }
        val node = checkNotNull(focused)
        val expectedGranularities =
            AccessibilityNodeInfo.MOVEMENT_GRANULARITY_LINE or
                AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PAGE
        assertEquals(
            expectedGranularities,
            node.movementGranularities and expectedGranularities,
            "The editable buffer must expose line and page movement",
        )
        assertEquals(SAVED_TEXT, node.text?.toString())
        assertNull(node.contentDescription)
        val title = instrumentation.targetContext.getString(R.string.decoy_note_text)
        assertTrue(generateSequence(node) { it.parent }.any { it.paneTitle?.toString() == title })
    }

    private fun ComposeUiTest.awaitNode(
        matcher: SemanticsMatcher,
        useUnmergedTree: Boolean = false,
    ) {
        waitUntil(timeoutMillis = 15_000) {
            onAllNodes(matcher, useUnmergedTree).fetchSemanticsNodes().size == 1
        }
    }

    private fun SemanticsNodeInteraction.assertEditorText(expected: String) {
        assertIsDisplayed()
        assertEquals(expected, fetchSemanticsNode().config[SemanticsProperties.EditableText].text)
    }

    private companion object {
        const val SAVED_TEXT = "Saved note\nSecond line"
    }
}
