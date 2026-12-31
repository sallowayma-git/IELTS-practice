package org.ielts.evo.android

import android.content.res.Configuration
import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class ReadingSetUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) {
            runCatching { screenshot("failure-${description.methodName}") }
        }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun draft() = runBlocking { app.sets.openDraft("practice-set-02").draft }
    @Before fun prepare() {
        app.database.clearAllTables()
        compose.waitUntil(20_000) { exists("library-list") }
    }
    private fun open() {
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-sets"))
        compose.onNodeWithTag("library-sets").performScrollTo().performClick()
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-practice-set-02"))
        compose.onNodeWithTag("open-practice-set-02").performScrollTo().performClick()
        compose.waitUntil(10_000) { exists("set-passage-1") }
    }
    private fun questions() {
        if (exists("pane-questions")) compose.onNodeWithTag("pane-questions").assertIsDisplayed().performClick()
        compose.waitUntil(10_000) { exists("question-list") }
    }
    private fun passage(index: Int, id: String) {
        compose.onNodeWithTag("set-passage-$index").performScrollTo().performClick()
        compose.waitUntil(10_000) { draft().activeAssetId == id }
        compose.waitForIdle()
    }
    private fun answerText(value: String) {
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("answer-q1"))
        val field = compose.onNodeWithTag("answer-q1").performScrollTo().assertIsDisplayed()
        val bounds = field.fetchSemanticsNode().boundsInWindow
        assertTrue(device.click(bounds.center.x.toInt(), bounds.center.y.toInt()))
        compose.waitUntil(10_000) { ViewCompat.getRootWindowInsets(compose.activity.window.decorView)?.isVisible(WindowInsetsCompat.Type.ime()) == true }
        field.performTextReplacement(value)
        field.assertIsDisplayed().assertTextContains(value)
    }
    private fun screenshot(name: String) {
        compose.waitForIdle()
        android.os.SystemClock.sleep(500)
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(folder, "reading-set-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }

    @Test fun wholeSetResumesAcrossPassagesAndSubmitsOneReviewableHistory() {
        open(); questions()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("option-q1-FALSE"))
        compose.onNodeWithTag("option-q1-FALSE").performClick()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("mark-q1"))
        compose.onNodeWithTag("mark-q1").performClick()
        compose.onNodeWithTag("pause").performScrollTo().performClick()
        passage(2, "p2-high-235"); questions(); answerText("Siberian polecat")
        compose.onNodeWithTag("answer-q1").performImeAction()
        compose.onNodeWithTag("question-jumps").performScrollTo().performScrollToNode(hasTestTag("set-jump-27"))
        compose.onNodeWithTag("set-jump-27").performClick()
        compose.waitUntil(10_000) { draft().activeAssetId == "p3-low-44" && draft().passages.getValue("p3-low-44").pane == "questions" }
        val correct = runBlocking { app.repository.assets().single { it.id == "p3-low-44" }.questions.first().correctAnswers.first() }
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("option-q1-$correct"))
        compose.onNodeWithTag("option-q1-$correct").performClick()
        compose.waitUntil(10_000) { draft().answeredCount == 3 }
        val pausedDuration = draft().durationMs
        compose.activityRule.scenario.recreate()
        compose.waitUntil(10_000) { exists("set-passage-3") }
        passage(1, "p1-high-24"); questions()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("option-q1-FALSE"))
        compose.onNodeWithTag("option-q1-FALSE").assertIsSelected()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("mark-q1"))
        compose.onNodeWithTag("mark-q1").assertTextContains("已标记")
        assertEquals(pausedDuration, draft().durationMs)
        compose.onNodeWithTag("leave-practice").performScrollTo().performClick()
        compose.waitUntil(10_000) { exists("library-list") }; open()
        compose.onNodeWithTag("submit-practice").performScrollTo().performClick()
        compose.onNodeWithTag("submit-message").assertTextContains("已答 3 / 40，还有 37 道题未作答", substring = true)
        screenshot("submission")
        compose.onNodeWithTag("confirm-submit").performClick()
        compose.waitUntil(10_000) { exists("set-review-score") }
        compose.onNodeWithTag("set-review-score").assertTextEquals("3 / 40")
        screenshot("result")
        compose.onNodeWithTag("review-set-passage-2").performClick()
        compose.onNodeWithTag("review-list").performScrollToNode(hasTestTag("review-score"))
        compose.onNodeWithTag("review-score").assertTextEquals("1 / 13")
        compose.onNodeWithTag("review-toggle-passage").performClick()
        compose.onNodeWithTag("passage-list").assertExists()
        compose.onNodeWithTag("review-history").performClick()
        compose.onNodeWithTag("records-history-tab").performClick()
        compose.waitUntil(10_000) { exists("history-count") }
        compose.onNodeWithTag("history-count").assertTextEquals("1 次练习记录")
        val record = runBlocking { app.repository.history.first().single() }
        assertEquals("set", record.kind)
        compose.onNodeWithTag("history-${record.key}").performScrollTo().performClick()
        compose.waitUntil(10_000) { exists("set-review-score") }
        compose.onNodeWithTag("set-review-score").assertTextEquals("3 / 40")
    }

    @Test fun setControlsRemainReachableWithKeyboardRotationDarkAndConfiguredFont() {
        val expectedFont = InstrumentationRegistry.getArguments().getString("expectedFontScale")?.toFloat()
        expectedFont?.let { assertEquals(it, app.resources.configuration.fontScale, .02f) }
        runBlocking { app.preferences.setTheme("dark") }
        open(); passage(2, "p2-high-235"); questions()
        val orientations = mutableSetOf<Int>()
        var lastAnswer = ""
        for (rotation in listOf(android.view.Surface.ROTATION_0, android.view.Surface.ROTATION_90)) {
            if (rotation == android.view.Surface.ROTATION_0) device.setOrientationNatural() else device.setOrientationLeft()
            compose.waitUntil(15_000) { device.displayRotation == rotation }
            // The retained wide-window profile has a landscape natural display.
            val landscape = device.displayWidth > device.displayHeight
            val expected = if (landscape) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT
            compose.waitUntil(15_000) { compose.activity.resources.configuration.orientation == expected }
            orientations += expected
            lastAnswer = if (landscape) "landscape retained" else "portrait retained"
            answerText(lastAnswer)
            screenshot(if (landscape) "landscape-keyboard" else "portrait-keyboard")
            compose.onNodeWithTag("answer-q1").performImeAction()
            compose.onNodeWithTag("submit-practice").performScrollTo().assertIsDisplayed().performClick()
            compose.onNodeWithTag("confirm-submit").assertIsDisplayed()
            compose.onNodeWithText("继续作答").performClick()
            passage(3, "p3-low-44"); passage(2, "p2-high-235"); questions()
        }
        assertEquals(setOf(Configuration.ORIENTATION_PORTRAIT, Configuration.ORIENTATION_LANDSCAPE), orientations)
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("answer-q1"))
        compose.onNodeWithTag("answer-q1").assertTextContains(lastAnswer)
        runBlocking { app.preferences.setTheme("light") }
    }
}
