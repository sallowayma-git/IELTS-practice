package org.ielts.evo.android

import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class VocabularyUpgradeUiTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()
    @Test fun reopenOriginalVocabularySnapshots() {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val original = EvoJson.decodeFromString<BackupSnapshot>(File(app.filesDir, "vocabulary-process.json").readText())
        compose.waitUntil(30_000) { compose.onAllNodesWithTag("library-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("nav-VOCABULARY").performClick(); compose.onNodeWithTag("vocabulary-saved-tab").performClick()
        val entry = EvoJson.decodeFromString<VocabularyEntry>(original.vocabulary.single().entryJson)
        compose.onNodeWithTag("vocabulary-entry-${entry.id}").performScrollTo().performClick()
        compose.onNodeWithTag("vocabulary-detail-word").assertTextEquals(entry.word)
        compose.onNodeWithTag("vocabulary-detail-meaning").assertTextEquals(entry.meaning)
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "upgrade-vocabulary.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }; image.recycle()
        assertEquals(original, runBlocking { app.backups.capture() }.copy(vocabularyStudy = emptyList()))
    }
}
