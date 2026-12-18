package org.ielts.evo.android

import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import java.io.File

class PracticeUiTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()

    @Before fun prepare() {
        app.database.clearAllTables()
        compose.waitUntil(20_000) { compose.onAllNodesWithTag("library-search").fetchSemanticsNodes().isNotEmpty() }
    }

    private fun screenshot(name: String) {
        compose.waitForIdle()
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        image.recycle()
    }

    private fun openRubber() {
        compose.onNodeWithTag("library-search").performTextReplacement("Rubber")
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-p1-high-24"))
        compose.onNodeWithTag("open-p1-high-24").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("submit-practice").fetchSemanticsNodes().isNotEmpty() }
        if (compose.onAllNodesWithTag("pane-questions").fetchSemanticsNodes().isNotEmpty()) compose.onNodeWithTag("pane-questions").performClick()
    }

    @Test fun readingCanBeResumedReviewedAndFoundInHistory() {
        screenshot("phone-library")
        openRubber()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("option-q1-FALSE"))
        compose.onNodeWithTag("option-q1-FALSE").performClick()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("mark-q1"))
        compose.onNodeWithTag("mark-q1").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithText("已保存").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("leave-practice").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("library-search").fetchSemanticsNodes().isNotEmpty() }
        openRubber()
        compose.activityRule.scenario.recreate()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("question-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("option-q1-FALSE"))
        compose.onNodeWithTag("option-q1-FALSE").assertIsSelected()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("mark-q1"))
        compose.onNodeWithTag("mark-q1").assertTextContains("已标记")
        screenshot("phone-practice")
        compose.onNodeWithTag("submit-practice").performClick()
        compose.onNodeWithText("还有 12 道题未作答。提交后可查看答案与解析，本次练习将保存到历史记录。").assertExists()
        compose.onNodeWithTag("confirm-submit").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("review-score").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("review-score").assertTextEquals("1 / 13")
        screenshot("phone-review")
        compose.onNodeWithTag("review-history").performClick()
        compose.onNodeWithText("1 / 13 题正确").assertExists()
        screenshot("phone-history")
    }

    @Test fun darkThemeKeepsLibraryReadable() {
        compose.onNodeWithTag("nav-SETTINGS").performClick()
        compose.onNodeWithTag("theme-dark").performClick()
        compose.onNodeWithTag("nav-LIBRARY").performClick()
        compose.onNodeWithText("今天，读懂一篇。").assertExists()
        screenshot("phone-dark")
        compose.onNodeWithTag("nav-SETTINGS").performClick()
        compose.onNodeWithTag("theme-light").performClick()
    }

    @Test fun wideWindowShowsPassageAndQuestionsTogether() {
        org.junit.Assume.assumeTrue(app.resources.configuration.screenWidthDp >= 840)
        openRubber()
        compose.onNodeWithTag("dual-pane").assertExists()
        compose.onNodeWithTag("passage-list").assertIsDisplayed()
        compose.onNodeWithTag("question-list").assertIsDisplayed()
        screenshot("tablet-practice")
    }
}
