package net.mullvad.mullvadvpn.feature.lansharing.impl

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import app.cash.turbine.test
import arrow.core.left
import arrow.core.right
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.test.TestCoroutineRule
import net.mullvad.mullvadvpn.lib.model.ConnectedWifi
import net.mullvad.mullvadvpn.lib.model.ForwardingAvailability
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalNetworkStatus
import net.mullvad.mullvadvpn.lib.model.LocalRuleInactiveReason
import net.mullvad.mullvadvpn.lib.model.LocalRuleState
import net.mullvad.mullvadvpn.lib.model.Prepared
import net.mullvad.mullvadvpn.lib.model.SetLocalNetworkAccessError
import net.mullvad.mullvadvpn.lib.model.Settings
import net.mullvad.mullvadvpn.lib.model.WifiUnknownReason
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.ExtendWith

@OptIn(ExperimentalCoroutinesApi::class)
@ExtendWith(TestCoroutineRule::class)
class LocalRuleViewModelTest {
    private val policy = LocalNetworkAccess()
    private val settings =
        MutableStateFlow<Settings?>(
            mockk<Settings> {
                every { allowLan } returns true
                every { localNetworkAccess } returns policy
            }
        )
    private val status = MutableStateFlow<LocalNetworkStatus?>(null)
    private val repository =
        mockk<SettingsRepository> {
            every { settingsUpdates } returns settings
            every { localNetworkStatus } returns status
            every { homeTunnelStatus } returns MutableStateFlow(null)
            coEvery { observeLocalNetworkForEditor() } coAnswers
                {
                    kotlinx.coroutines.awaitCancellation()
                }
        }
    private val handle = SavedStateHandle()
    private lateinit var viewModel: LocalNetworkSharingViewModel

    @BeforeEach
    fun setup() {
        viewModel =
            LocalNetworkSharingViewModel(
                false,
                repository,
                handle,
                mockk { every { prepare() } returns Prepared.right() },
            )
    }

    private fun content() = (viewModel.uiState.value as Lc.Content).value

    private fun publishPolicy(value: LocalNetworkAccess) {
        settings.value = mockk {
            every { allowLan } returns false
            every { localNetworkAccess } returns value
        }
    }

    @AfterEach
    fun tearDown() {
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun `should keep one editor observation lease through draft and wifi changes`() = runTest {
        var acquired = 0
        var released = 0
        coEvery { repository.observeLocalNetworkForEditor() } coAnswers
            {
                acquired++
                try {
                    kotlinx.coroutines.awaitCancellation()
                } finally {
                    released++
                }
            }
        assertFalse(checkNotNull(settings.value?.localNetworkAccess).enabled)
        viewModel.uiState.test {
            awaitItem()
            viewModel.edit(null)
            runCurrent()
            assertEquals(1 to 0, acquired to released)
            for (name in listOf("P", "Pr", "Printer")) {
                viewModel.ruleEditor.updateDraft { it.copy(name = name, addresses = "10.0.0.0/8") }
                runCurrent()
                assertEquals(1 to 0, acquired to released)
            }
            status.value =
                LocalNetworkStatus(
                    1u,
                    true,
                    ForwardingAvailability.Off,
                    ConnectedWifi.Unknown(WifiUnknownReason.PermissionMissing),
                    emptyList(),
                )
            viewModel.useConnectedWifi()
            runCurrent()
            assertNotNull(content().editor.wifiMessage)
            assertEquals(1 to 0, acquired to released)
            status.value =
                checkNotNull(status.value)
                    .copy(
                        revision = 2u,
                        currentWifi =
                            ConnectedWifi.Known(
                                checkNotNull(
                                    net.mullvad.mullvadvpn.lib.model.SsidIdentity.fromBytes(
                                        "Home".toByteArray()
                                    )
                                )
                            ),
                    )
            runCurrent()
            assertNull(content().editor.wifiMessage)
            assertEquals(1 to 0, acquired to released)
            viewModel.ruleEditor.close()
            runCurrent()
            assertTrue(content().editor.confirmDiscard)
            assertEquals(1 to 0, acquired to released)
            viewModel.ruleEditor.discard()
            runCurrent()
            assertNull(content().editor.draft)
            assertEquals(1 to 1, acquired to released)
            coVerify(exactly = 1) { repository.observeLocalNetworkForEditor() }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should retain exact draft through saved state and keep or discard explicitly`() = runTest {
        viewModel.uiState.test {
            awaitItem()
            viewModel.edit(null)
            viewModel.ruleEditor.updateDraft { it.copy(name = "  unchanged text  ") }
            viewModel.ruleEditor.close()
            runCurrent()
            assertTrue(content().editor.confirmDiscard)
            viewModel.ruleEditor.keepEditing()
            runCurrent()
            assertFalse(content().editor.confirmDiscard)
            assertEquals("  unchanged text  ", content().editor.draft?.name)
            val restored =
                LocalNetworkSharingViewModel(
                    false,
                    repository,
                    handle,
                    mockk { every { prepare() } returns Prepared.right() },
                )
            restored.uiState.test {
                awaitItem()
                runCurrent()
                assertEquals(content().editor, (restored.uiState.value as Lc.Content).value.editor)
                cancelAndIgnoreRemainingEvents()
            }
            restored.viewModelScope.cancel()
            viewModel.ruleEditor.discard()
            runCurrent()
            assertNull(content().editor.draft)
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should send expected current policy and close editor on success without readback`() =
        runTest {
            coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
            viewModel.uiState.test {
                awaitItem()
                viewModel.edit(null)
                viewModel.ruleEditor.updateDraft {
                    it.copy(addresses = "10.0.0.0/8", name = "Home")
                }
                viewModel.save()
                runCurrent()
                coVerify(exactly = 1) {
                    repository.setLocalNetworkAccess(
                        match { it.rules.single().name == "Home" },
                        policy,
                    )
                }
                assertNull(content().editor.draft)
                assertFalse(content().saving)
                assertEquals(policy, settings.value?.localNetworkAccess)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `should preserve draft and map conflict invalid and unknown save errors`() = runTest {
        viewModel.uiState.test {
            awaitItem()
            viewModel.edit(null)
            viewModel.ruleEditor.updateDraft { it.copy(addresses = "10.0.0.0/8") }
            listOf(
                    SetLocalNetworkAccessError.Conflict to R.string.local_access_conflict,
                    SetLocalNetworkAccessError.Invalid to R.string.local_access_invalid_rule,
                    SetLocalNetworkAccessError.Unknown(IllegalStateException()) to
                        R.string.local_access_save_failed,
                )
                .forEach { (error, message) ->
                    coEvery { repository.setLocalNetworkAccess(any(), any()) } returns error.left()
                    viewModel.save()
                    runCurrent()
                    assertNotNull(content().editor.draft)
                    assertEquals(message, content().error)
                }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should map repository status directly without revision ordering`() = runTest {
        viewModel.uiState.test {
            awaitItem()
            runCurrent()
            val sample =
                LocalNetworkStatus(
                    5u,
                    true,
                    ForwardingAvailability.NotAvailable,
                    ConnectedWifi.Unknown(WifiUnknownReason.NotOnWifi),
                    emptyList(),
                )
            status.value = sample
            runCurrent()
            assertEquals(sample, content().status)
            status.value = sample.copy(revision = 1u)
            runCurrent()
            assertEquals(1uL, content().status?.revision)
            assertTrue(content().lanSharingEnabled)
            assertEquals(policy, content().policy)
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should give every condition reason its own readable message`() {
        val messages = LocalRuleInactiveReason.entries.map { LocalRuleState.Inactive(it).message() }
        assertEquals(12, messages.distinct().size)
        assertFalse(LocalRuleState.ConditionsMet.message() in messages)
        assertEquals(R.string.local_access_waiting_status, (null as LocalRuleState?).message())
    }

    @Test
    fun `should preserve other rules and ordering when editing then delete by id`() = runTest {
        val first =
            LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                .rule()!!
        val second = first.copy(id = java.util.UUID.randomUUID(), name = "Other")
        val current = LocalNetworkAccess(true, listOf(first, second))
        settings.value = mockk {
            every { allowLan } returns false
            every { localNetworkAccess } returns current
        }
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        viewModel.uiState.test {
            awaitItem()
            viewModel.edit(first)
            viewModel.ruleEditor.updateDraft { it.copy(name = "Edited") }
            viewModel.save()
            runCurrent()
            coVerify {
                repository.setLocalNetworkAccess(
                    current.copy(rules = listOf(first.copy(name = "Edited"), second)),
                    current,
                )
            }
            viewModel.requestDelete(first)
            viewModel.delete(first.id)
            runCurrent()
            coVerify {
                repository.setLocalNetworkAccess(current.copy(rules = listOf(second)), current)
            }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should ask for wifi access when turning on local rules that name a wifi`() = runTest {
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        val rule =
            checkNotNull(
                LocalRuleDraft(
                        java.util.UUID.randomUUID().toString(),
                        addresses = "10.0.0.0/8",
                        wifiNames = listOf(LocalWifiDraft("Office")),
                    )
                    .rule()
            )
        publishPolicy(LocalNetworkAccess(rules = listOf(rule)))
        viewModel.uiSideEffect.test {
            viewModel.setPolicyEnabled(true)
            assertEquals(LocalNetworkSharingSideEffect.RequestLocalAccess(true), awaitItem())
        }
    }

    @Test
    fun `should compare current policy when toggling and never request location`() = runTest {
        coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
        viewModel.setPolicyEnabled(true)
        runCurrent()
        coVerify(exactly = 1) {
            repository.setLocalNetworkAccess(policy.copy(enabled = true), policy)
        }
        val invalidRule =
            checkNotNull(
                    LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                        .rule()
                )
                .copy(cidrs = emptyList())
        viewModel.uiState.test {
            awaitItem()
            for (unreadable in listOf(null, LocalNetworkAccess(rules = listOf(invalidRule)))) {
                settings.value = mockk {
                    every { allowLan } returns true
                    every { localNetworkAccess } returns unreadable
                }
                runCurrent()
                assertTrue(content().lanSharingEnabled)
                assertFalse(content().policyEditable)
                viewModel.setPolicyEnabled(false)
                viewModel.edit(null)
                viewModel.delete(invalidRule.id)
                runCurrent()
                assertNull(content().editor.draft)
            }
            settings.value = mockk {
                every { allowLan } returns true
                every { localNetworkAccess } returns policy
            }
            runCurrent()
            viewModel.edit(null)
            viewModel.ruleEditor.updateDraft { it.copy(name = "Unsaved draft") }
            runCurrent()
            val draft = content().editor.draft
            settings.value = mockk {
                every { allowLan } returns true
                every { localNetworkAccess } returns null
            }
            runCurrent()
            viewModel.ruleEditor.close()
            runCurrent()
            assertFalse(content().policyEditable)
            assertEquals(draft, content().editor.draft)
            assertTrue(content().editor.confirmDiscard)
            viewModel.ruleEditor.keepEditing()
            runCurrent()
            assertEquals(draft, content().editor.draft)
            viewModel.ruleEditor.discard()
            runCurrent()
            assertNull(content().editor.draft)
            coVerify(exactly = 1) { repository.setLocalNetworkAccess(any(), any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should retain the displayed delete snapshot and cancel without changing policy`() =
        runTest {
            val rule =
                LocalRuleDraft(
                        java.util.UUID.randomUUID().toString(),
                        name = "Printer",
                        addresses = "10.0.0.0/8",
                    )
                    .rule()!!
            settings.value = mockk {
                every { allowLan } returns false
                every { localNetworkAccess } returns LocalNetworkAccess(rules = listOf(rule))
            }
            viewModel.uiState.test {
                awaitItem()
                viewModel.requestDelete(rule.copy(name = "Stale row name"))
                runCurrent()
                assertEquals(
                    LocalRuleDeleteTarget(LocalRuleDraft.from(rule.copy(name = "Stale row name"))),
                    content().deleteTarget,
                )
                assertEquals("Stale row name", content().deleteTarget?.displayName("Unnamed rule"))
                viewModel.delete(rule.id)
                runCurrent()
                assertEquals(R.string.local_access_conflict, content().error)
                assertNotNull(content().deleteTarget)
                viewModel.requestDelete(null)
                runCurrent()
                assertNull(content().deleteTarget)
                assertNull(content().error)
                coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `should carry an unnamed delete target and use the same confirmation for empty and populated lists`() =
        runTest {
            val rule =
                LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                    .rule()!!
            val current = LocalNetworkAccess(rules = listOf(rule))
            settings.value = mockk {
                every { allowLan } returns false
                every { localNetworkAccess } returns current
            }
            coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
            viewModel.uiState.test {
                awaitItem()
                viewModel.requestDelete(rule)
                runCurrent()
                assertEquals("Unnamed rule", content().deleteTarget?.displayName("Unnamed rule"))
                assertEquals(R.string.local_access_confirmation, content().confirmationMessage())
                assertEquals(
                    content().confirmationMessage(),
                    content().copy(policy = LocalNetworkAccess()).confirmationMessage(),
                )
                viewModel.delete(rule.id)
                runCurrent()
                assertNull(content().deleteTarget)
                coVerify(exactly = 1) {
                    repository.setLocalNetworkAccess(current.copy(rules = emptyList()), current)
                }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure existing edit retains original and draft across remote changes deletion and repeated save`() =
        runTest {
            val original =
                LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
            val rule = checkNotNull(original.rule())
            publishPolicy(policy.copy(rules = listOf(rule)))
            viewModel.uiState.test {
                awaitItem()
                viewModel.edit(rule)
                viewModel.ruleEditor.updateDraft { it.copy(name = "My edit") }
                runCurrent()
                val editing = content().editor
                assertEquals(original, editing.original)
                for (rules in listOf(listOf(rule.copy(enabled = false)), emptyList())) {
                    publishPolicy(policy.copy(rules = rules))
                    repeat(2) {
                        viewModel.save()
                        runCurrent()
                        assertEquals(R.string.local_access_conflict, content().error)
                        assertEquals(editing, content().editor)
                    }
                }
                val restored =
                    LocalNetworkSharingViewModel(
                        false,
                        repository,
                        handle,
                        mockk { every { prepare() } returns Prepared.right() },
                    )
                restored.save()
                runCurrent()
                assertEquals(editing, handle.get<LocalEditorState>("local-rule-editor"))
                restored.viewModelScope.cancel()
                coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure new rule refuses an id that appeared while its editor was open`() = runTest {
        viewModel.uiState.test {
            awaitItem()
            viewModel.edit(null)
            viewModel.ruleEditor.updateDraft { it.copy(addresses = "10.0.0.0/8") }
            runCurrent()
            val editing = content().editor
            assertNull(editing.original)
            publishPolicy(policy.copy(rules = listOf(checkNotNull(editing.draft?.rule()))))
            viewModel.save()
            runCurrent()
            assertEquals(R.string.local_access_conflict, content().error)
            assertEquals(editing, content().editor)
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure editing preserves unrelated policy updates and passes their exact snapshot to CAS`() =
        runTest {
            val rule =
                checkNotNull(
                    LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                        .rule()
                )
            publishPolicy(policy.copy(rules = listOf(rule)))
            coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
            viewModel.uiState.test {
                awaitItem()
                viewModel.edit(rule)
                viewModel.ruleEditor.updateDraft { it.copy(name = "Edited") }
                val other = rule.copy(id = java.util.UUID.randomUUID(), name = "Other")
                val current =
                    policy.copy(
                        enabled = true,
                        rules = listOf(other, rule),
                        skipLocalRulesForExcludedApps = false,
                    )
                publishPolicy(current)
                viewModel.save()
                runCurrent()
                coVerify(exactly = 1) {
                    repository.setLocalNetworkAccess(
                        current.copy(rules = listOf(other, rule.copy(name = "Edited"))),
                        current,
                    )
                }
                assertNull(content().editor.draft)
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure delete refuses missing mismatched changed and removed targets without losing confirmation`() =
        runTest {
            val rule =
                checkNotNull(
                    LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                        .rule()
                )
            publishPolicy(policy.copy(rules = listOf(rule)))
            viewModel.uiState.test {
                awaitItem()
                viewModel.delete(rule.id)
                runCurrent()
                assertEquals(R.string.local_access_conflict, content().error)
                assertNull(content().deleteTarget)
                viewModel.requestDelete(rule)
                viewModel.delete(java.util.UUID.randomUUID())
                runCurrent()
                val target = LocalRuleDeleteTarget(LocalRuleDraft.from(rule))
                assertEquals(target, content().deleteTarget)
                assertEquals(R.string.local_access_conflict, content().error)
                for (rules in listOf(listOf(rule.copy(name = "Remote")), emptyList())) {
                    publishPolicy(policy.copy(rules = rules))
                    viewModel.delete(rule.id)
                    runCurrent()
                    assertEquals(target, content().deleteTarget)
                    assertEquals(R.string.local_access_conflict, content().error)
                }
                coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure delete retains confirmation on persistence failure and clears only after success`() =
        runTest {
            val rule =
                checkNotNull(
                    LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                        .rule()
                )
            publishPolicy(policy.copy(rules = listOf(rule)))
            viewModel.uiState.test {
                awaitItem()
                viewModel.requestDelete(rule)
                val current = policy.copy(enabled = true, rules = listOf(rule))
                publishPolicy(current)
                for (failure in
                    listOf(
                        SetLocalNetworkAccessError.Conflict,
                        SetLocalNetworkAccessError.Unknown(IllegalStateException()),
                    )) {
                    coEvery { repository.setLocalNetworkAccess(any(), any()) } returns
                        failure.left()
                    viewModel.delete(rule.id)
                    runCurrent()
                    assertEquals(
                        LocalRuleDeleteTarget(LocalRuleDraft.from(rule)),
                        content().deleteTarget,
                    )
                    assertEquals(failure.message(), content().error)
                }
                coEvery { repository.setLocalNetworkAccess(any(), any()) } returns Unit.right()
                viewModel.delete(rule.id)
                runCurrent()
                assertNull(content().deleteTarget)
                coVerify(exactly = 3) {
                    repository.setLocalNetworkAccess(current.copy(rules = emptyList()), current)
                }
                cancelAndIgnoreRemainingEvents()
            }
        }

    @Test
    fun `ensure delete still refuses an invalid policy and retains its target`() = runTest {
        val rule =
            checkNotNull(
                LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                    .rule()
            )
        publishPolicy(policy.copy(rules = listOf(rule)))
        viewModel.uiState.test {
            awaitItem()
            viewModel.requestDelete(rule)
            publishPolicy(policy.copy(rules = listOf(rule, rule)))
            viewModel.delete(rule.id)
            runCurrent()
            assertEquals(LocalRuleDeleteTarget(LocalRuleDraft.from(rule)), content().deleteTarget)
            coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `ensure delete keeps its target while persistence is pending`() = runTest {
        val rule =
            checkNotNull(
                LocalRuleDraft(java.util.UUID.randomUUID().toString(), addresses = "10.0.0.0/8")
                    .rule()
            )
        val current = policy.copy(rules = listOf(rule))
        publishPolicy(current)
        val persisted = CompletableDeferred<Unit>()
        coEvery { repository.setLocalNetworkAccess(any(), any()) } coAnswers
            {
                persisted.await()
                Unit.right()
            }
        viewModel.uiState.test {
            awaitItem()
            viewModel.requestDelete(rule)
            viewModel.delete(rule.id)
            runCurrent()
            assertTrue(content().saving)
            assertEquals(LocalRuleDeleteTarget(LocalRuleDraft.from(rule)), content().deleteTarget)
            viewModel.requestDelete(null)
            viewModel.delete(rule.id)
            runCurrent()
            assertNotNull(content().deleteTarget)
            coVerify(exactly = 1) {
                repository.setLocalNetworkAccess(current.copy(rules = emptyList()), current)
            }
            persisted.complete(Unit)
            runCurrent()
            assertFalse(content().saving)
            assertNull(content().deleteTarget)
            cancelAndIgnoreRemainingEvents()
        }
    }

    @Test
    fun `should reject invalid draft before persistence and close untouched editor without discard`() =
        runTest {
            viewModel.uiState.test {
                awaitItem()
                viewModel.edit(null)
                viewModel.save()
                runCurrent()
                assertEquals(R.string.local_access_invalid_rule, content().error)
                coVerify(exactly = 0) { repository.setLocalNetworkAccess(any(), any()) }
                viewModel.ruleEditor.close()
                runCurrent()
                assertNull(content().editor.draft)
                assertFalse(content().editor.confirmDiscard)
                cancelAndIgnoreRemainingEvents()
            }
        }
}
