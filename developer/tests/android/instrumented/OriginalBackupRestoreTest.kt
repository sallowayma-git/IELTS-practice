package org.ielts.evo.android

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import java.util.regex.Pattern
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

/** Reads an unchanged document exported by the hash-pinned historical APK. */
class OriginalBackupRestoreTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private fun sourceVersion(): String = when (InstrumentationRegistry.getArguments().getString("upgradeBaseline")) {
        "p3-beta3" -> "0.2.0-beta.3（4）"
        "p3-beta4" -> "0.2.0-beta.4（5）"
        "p3-beta5" -> "0.2.0-beta.5（6）"
        "p3-stable" -> "0.2.0（7）"
        "p4-beta1" -> "0.3.0-beta.1（8）"
        "p4-beta2" -> "0.3.0-beta.2（9）"
        "p4-beta3" -> "0.3.0-beta.3（10）"
        "p4-beta4" -> "0.3.0-beta.4（11）"
        "p4-beta5" -> "0.3.0-beta.5（12）"
        else -> error("An original export-capable baseline must be selected")
    }
    private fun expected() = when (InstrumentationRegistry.getArguments().getString("upgradeBaseline")) {
        "p4-beta5" -> originalStatisticsSnapshot()
        "p4-beta3" -> elevenTableFixture()
        "p4-beta4" -> thirteenTableFixture()
        "p4-beta2" -> tenTableFixture()
        "p4-beta1" -> sixTableFixture().backfillMistakes()
        else -> backupFixture().backfillMistakes()
    }
    private fun waitFor(tag: String) = compose.waitUntil(20_000) {
        compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    }
    private fun action(tag: String) {
        compose.onNodeWithTag("settings-list").performScrollToNode(hasTestTag(tag))
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }
    @Test fun previewAndRestoreOriginalExport() {
        val version = sourceVersion()
        // P4-01 uses the same six-table fixture for its upgrade seed and export.
        // Add newer local work so this proves replacement, including review cleanup.
        runBlocking {
            val attempt = app.repository.submit(app.repository.openDraft("p3-high-229").draft)
            val entry = app.mistakes.mistakes.first().first { it.source.attemptId == attempt.id }.entry
            app.mistakes.submit(requireNotNull(app.mistakes.openDraft(entry.id).draft))
            app.mistakes.openDraft(entry.id)
            val word = org.ielts.evo.android.domain.EvoJson.decodeFromString<org.ielts.evo.android.domain.VocabularyEntry>(elevenTableFixture().vocabulary.single().entryJson)
            val selected = app.vocabulary.collect(word.copy(revision = 0), app.database.operations.generation.value)
            val generation = app.database.operations.generation.value
            val draft = app.dictation.create(listOf(selected), dictationTestVoice, null, generation).heard(dictationTestVoice)
            app.dictation.save(draft, generation); app.dictation.submit(draft, true, generation)
            app.dictation.create(listOf(selected), dictationTestVoice, null, generation)
            app.database.vocabularyStudyDao().insert(org.ielts.evo.android.data.VocabularyStudyEntity.from(
                fourteenTableFixture().vocabularyStudy.first { it.kind == "lookup" }.copy(id = "11bb5c9d-99a7-4615-bd2b-d7e280591771")))
        }
        val before = runBlocking { app.backups.capture() }
        assertNotEquals(expected(), before)
        assertTrue(before.reviewDrafts.isNotEmpty() && before.reviewAttempts.isNotEmpty())
        waitFor("library-list"); compose.onNodeWithTag("nav-SETTINGS").performClick(); waitFor("settings-list")
        action("backup-restore")
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        compose.waitUntil(20_000) { device.hasObject(By.pkg(Pattern.compile(".*documentsui"))) }
        selectBackupDocument(device, By.text(Pattern.compile("IELTS-EVO-learning-backup-.*\\.zip")))
        waitFor("restore-preview")
        compose.onNode(hasText("来源版本：$version", substring = true)).assertExists()
        if (InstrumentationRegistry.getArguments().getString("upgradeBaseline") !in setOf("p4-beta3", "p4-beta4", "p4-beta5"))
            compose.onNode(hasText("清空本机词汇", substring = true)).assertExists()
        if (InstrumentationRegistry.getArguments().getString("upgradeBaseline") !in setOf("p4-beta4", "p4-beta5"))
            compose.onNode(hasText("清空本机全部听写", substring = true)).assertExists()
        if (InstrumentationRegistry.getArguments().getString("upgradeBaseline") != "p4-beta5")
            compose.onNode(hasText("清空本机全部查词和词条详情计时", substring = true)).assertExists()
        else compose.onNode(hasText("清空本机全部查词和词条详情计时", substring = true)).assertDoesNotExist()
        assertEquals(before, runBlocking { app.backups.capture() })
        action("restore-review-confirm")
        if (InstrumentationRegistry.getArguments().getString("upgradeBaseline") !in setOf("p4-beta4", "p4-beta5"))
            compose.onNode(hasText("本机全部听写草稿和结果将清空", substring = true)).assertExists()
        if (InstrumentationRegistry.getArguments().getString("upgradeBaseline") != "p4-beta5")
            compose.onNode(hasText("本机全部查词和词条详情计时将清空", substring = true)).assertExists()
        compose.onNodeWithTag("restore-confirm").performClick()
        compose.waitUntil(20_000) {
            compose.onAllNodes(hasTestTag("restore-status") and hasText("已完整恢复", substring = true))
                .fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
        }
        assertEquals(expected(), runBlocking { app.backups.capture() })
    }
    @Test fun verifyRestoredAfterRestart() {
        sourceVersion()
        waitFor("library-list")
        assertEquals(expected(), runBlocking { app.backups.capture() })
    }
}
