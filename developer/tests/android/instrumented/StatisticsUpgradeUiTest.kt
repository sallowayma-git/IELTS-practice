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

class StatisticsUpgradeUiTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()
    @Test fun reopenOriginalFourteenCategoryStatistics() {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val original = originalStatisticsSnapshot()
        compose.waitUntil(30_000) { compose.onAllNodesWithTag("library-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("nav-HISTORY").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("statistics-total").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("statistics-list").performScrollToNode(hasTestTag("statistics-vocabulary"))
        compose.onNodeWithTag("statistics-vocabulary").assertExists()
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "upgrade-fourteen-category-statistics.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }; image.recycle()
        assertEquals(original, runBlocking { app.backups.capture() })
    }
    @Test fun reopenOriginalDictationStatistics() {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val original = EvoJson.decodeFromString<BackupSnapshot>(File(app.filesDir, "dictation-process-expected.json").readText())
        compose.waitUntil(30_000) { compose.onAllNodesWithTag("library-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("nav-HISTORY").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("statistics-total").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("statistics-list").performScrollToNode(hasTestTag("statistics-dictation"))
        compose.onNodeWithTag("statistics-dictation").assert(hasAnyDescendant(hasText("完成 1 轮 · 1 词次")))
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "upgrade-statistics.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }; image.recycle()
        assertEquals(original, runBlocking { app.backups.capture() })
    }
}
