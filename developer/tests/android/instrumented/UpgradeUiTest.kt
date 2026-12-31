package org.ielts.evo.android

import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

/** Opens existing upgrade data. Never clears, submits or replaces a draft. */
class UpgradeUiTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()

    private fun waitFor(tag: String) = compose.waitUntil(20_000) {
        compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    }

    private fun screenshot(name: String) {
        compose.waitForIdle()
        android.os.SystemClock.sleep(500)
        val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        File(folder, "upgrade-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }

    @Test fun reopenPreservedDraftHistoryAndAnnotations() {
        val baseline = InstrumentationRegistry.getArguments().getString("upgradeBaseline")
        require(baseline in setOf("p1", "p2-04", "p2-05", "p2-beta2", "p3-beta3", "p3-beta4", "p3-beta5", "p3-stable"))
        val attempt = runBlocking { app.repository.history.first().single() }
        val original = runBlocking { app.repository.attempt(attempt.id) }
        waitFor("library-list")
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-search"))
        val title = runBlocking { app.repository.openDraft("p2-high-235").asset.title }
        compose.onNodeWithTag("library-search").performScrollTo().performTextReplacement(title)
        compose.onNodeWithTag("library-search").performImeAction()
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-p2-high-235"))
        compose.onNodeWithTag("open-p2-high-235").performScrollTo().performClick()
        waitFor("question-list")
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("answer-q1"))
        compose.onNodeWithTag("answer-q1").assertTextContains("Siberian polecat")
        screenshot("draft")
        if (compose.onAllNodesWithTag("pane-passage").fetchSemanticsNodes().isNotEmpty()) {
            compose.onNodeWithTag("pane-passage").performClick()
        }
        waitFor("annotations-open")
        compose.onNodeWithTag("annotations-open").performClick()
        waitFor("annotations-list")
        if (baseline != "p1") compose.onNodeWithText("persisted draft note").assertExists()
        screenshot("draft-annotations")
        compose.onNodeWithText("关闭").performClick()
        compose.onNodeWithTag("leave-practice").performClick()
        waitFor("library-list")
        compose.onNodeWithTag("nav-HISTORY").performClick()
        compose.onNodeWithTag("records-history-tab").performClick()
        waitFor("history-list")
        compose.onNodeWithTag("history-list").performScrollToNode(hasTestTag("history-${attempt.id}"))
        compose.onNodeWithTag("history-${attempt.id}").performClick()
        waitFor("review-score")
        compose.onNodeWithTag("review-score").assertTextEquals("1 / 13")
        screenshot("history")
        compose.onNodeWithTag("review-toggle-passage").performClick()
        waitFor("annotations-open")
        compose.onNodeWithTag("annotations-open").performClick()
        waitFor("annotations-list")
        if (baseline != "p1") compose.onNodeWithText("persisted history note").assertExists()
        screenshot("history-annotations")
        compose.onNodeWithText("关闭").performClick()
        assertEquals(original, runBlocking { app.repository.attempt(attempt.id) })
        assertEquals(listOf("Siberian polecat"), runBlocking { app.repository.openDraft("p2-high-235").draft.answers["q1"] })
    }
}
