package org.ielts.evo.android

import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import org.junit.Rule
import org.junit.Test

/** Read-only UI journey over data seeded by the original P4-01 APK. */
class MistakeUpgradeUiTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()
    @Test fun reopenOriginalSetHistoryAndBackfilledMistakes() {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
        compose.waitUntil(20_000) { exists("library-list") }
        compose.onNodeWithTag("nav-HISTORY").performClick()
        compose.onNodeWithTag("records-history-tab").performClick()
        val set = runBlocking { app.repository.history.first().single { it.kind == "set" } }
        compose.waitUntil(10_000) { exists("history-count") }
        compose.onNodeWithTag("history-${set.key}").performScrollTo().performClick()
        compose.waitUntil(10_000) { exists("set-review-score") }
        compose.onNodeWithTag("set-review-score").assertTextEquals("0 / 40")
        compose.onNodeWithTag("review-history").performClick()
        compose.onNodeWithTag("records-history-tab").performClick()
        compose.waitUntil(10_000) { exists("nav-MISTAKES") }
        compose.onNodeWithTag("nav-MISTAKES").performClick()
        compose.waitUntil(10_000) { exists("mistake-item") }
        compose.onNodeWithTag("mistake-list").performScrollToNode(hasTestTag("mistake-item"))
        compose.onAllNodesWithTag("mistake-item")[0].performClick()
        compose.waitUntil(10_000) { exists("mistake-retry") }
        compose.onNodeWithTag("mistake-questions").performScrollToNode(hasTestTag("mistake-reference-answer"))
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(folder, "upgrade-p4-mistake.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }
}
