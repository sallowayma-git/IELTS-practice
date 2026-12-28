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
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class MistakeUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private lateinit var entry: MistakeEntry
    private lateinit var answer: String
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) { runCatching { screenshot("failure-${description.methodName}") } }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    @Before fun prepare() {
        app.database.clearAllTables()
        compose.waitUntil(20_000) { exists("library-list") }
        runBlocking {
            val session = app.repository.openDraft("p2-high-235")
            val original = app.repository.submit(session.draft)
            val rows = app.mistakes.mistakes.first { it.isNotEmpty() }
            entry = rows.single { it.entry.unitKind == "question" && it.entry.unitId == "q1" }.entry
            rows.filter { it.entry.id != entry.id }.forEach { app.mistakes.delete(it.entry.id) }
            answer = original.asset.questions.single { it.id == "q1" }.correctAnswers.first()
            app.repository.deleteHistory(app.repository.history.first())
        }
        compose.onNodeWithTag("nav-MISTAKES").performClick()
        compose.waitUntil(10_000) { exists("mistake-item") }
    }
    private fun detail() {
        compose.onNodeWithTag("mistake-list").performScrollToNode(hasTestTag("mistake-item"))
        compose.onNodeWithTag("mistake-item").performClick()
        compose.waitUntil(10_000) { exists("mistake-retry") }
    }
    private fun retry() {
        compose.onNodeWithTag("mistake-retry").performScrollTo().performClick()
        compose.waitUntil(10_000) { exists("mistake-submit") }
        if (exists("mistake-pane-questions")) compose.onNodeWithTag("mistake-pane-questions").performScrollTo().performClick()
        compose.onNodeWithTag("mistake-questions").performScrollToNode(hasTestTag("answer-q1"))
    }
    private fun back(toList: Boolean = false) {
        compose.onNodeWithTag("mistake-back").performScrollTo().performClick()
        compose.waitUntil(10_000) { if (toList) exists("mistake-list")
            else exists("mistake-retry") && !exists("mistake-submit") && !exists("mistake-result") }
    }
    private fun submit() {
        compose.onNodeWithTag("mistake-submit").performScrollTo().performClick()
        compose.onNodeWithTag("mistake-submit-confirm").performClick()
        compose.waitUntil(10_000) { exists("mistake-result") }
    }
    private fun screenshot(name: String) {
        compose.waitForIdle()
        android.os.SystemClock.sleep(500)
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(folder, "mistake-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }

    @Test fun independentMistakeResumesMovesBetweenGroupsAndDeletesSeparately() {
        compose.onNodeWithTag("mistake-filter-pending").assertIsSelected()
        detail()
        compose.onNodeWithTag("mistake-source-deleted").performScrollTo().assertIsDisplayed()
        compose.onNodeWithTag("mistake-questions").performScrollToNode(hasTestTag("mistake-reference-answer"))
        compose.onNodeWithTag("mistake-reference-answer").assertTextContains(answer, substring = true)
        retry()
        compose.onAllNodesWithTag("mistake-reference-answer").assertCountEquals(0)
        compose.onNodeWithTag("answer-q1").performTextReplacement(answer)
        compose.onNodeWithTag("answer-q1").performImeAction()
        compose.onNodeWithTag("mistake-pause").performScrollTo().performClick()
        compose.waitUntil(10_000) { runBlocking { app.mistakes.detail(entry.id).draft?.practice?.manuallyPaused == true } }
        val saved = runBlocking { app.mistakes.detail(entry.id).draft!! }
        compose.activityRule.scenario.recreate()
        compose.waitUntil(10_000) { exists("mistake-submit") }
        compose.onNodeWithTag("mistake-questions").performScrollToNode(hasTestTag("answer-q1"))
        compose.onNodeWithTag("answer-q1").assertTextContains(answer)
        back(); compose.waitUntil(10_000) { exists("mistake-retry") }
        retry()
        assertEquals(saved.id, runBlocking { app.mistakes.detail(entry.id).draft!!.id })
        assertEquals(saved.practice.durationMs, runBlocking { app.mistakes.detail(entry.id).draft!!.practice.durationMs })
        submit(); compose.onNodeWithTag("mistake-result").assertTextContains("已答对", substring = true)
        screenshot("correct-result")
        back(); back(toList = true); compose.waitUntil(10_000) { exists("mistake-empty") }
        compose.onNodeWithTag("mistake-filter-correct").performClick()
        compose.waitUntil(10_000) { exists("mistake-item") }; detail(); retry()
        compose.onNodeWithTag("answer-q1").assertTextContains("", substring = false)
        assertTrue(runBlocking { app.mistakes.detail(entry.id).draft!!.practice.answers.isEmpty() })
        submit(); compose.onNodeWithTag("mistake-result").assertTextContains("待复习", substring = true)
        back(); back(toList = true); compose.waitUntil(10_000) { exists("mistake-empty") }
        compose.onNodeWithTag("mistake-filter-pending").performClick()
        compose.waitUntil(10_000) { exists("mistake-item") }; detail()
        compose.onNodeWithTag("mistake-questions").performScrollToNode(hasTestTag("mistake-delete"))
        compose.onNodeWithTag("mistake-delete").performClick()
        compose.onNodeWithText("取消").performClick()
        assertEquals(2, runBlocking { app.mistakes.detail(entry.id).attempts.size })
        compose.onNodeWithTag("mistake-delete").performClick()
        compose.onNodeWithTag("mistake-delete-confirm").performClick()
        compose.waitUntil(10_000) { exists("mistake-empty") }
        compose.activityRule.scenario.recreate()
        compose.waitUntil(10_000) { exists("mistake-empty") }
        assertTrue(runBlocking { app.mistakes.mistakes.first().isEmpty() })
        assertTrue(runBlocking { app.database.mistakeReviewDao().sources().isEmpty() })
    }

    @Test fun reviewControlsStayReachableWithRotationKeyboardDarkAndConfiguredFont() {
        InstrumentationRegistry.getArguments().getString("expectedFontScale")?.toFloat()?.let {
            assertEquals(it, app.resources.configuration.fontScale, .02f)
        }
        runBlocking { app.preferences.setTheme("dark") }
        detail(); retry()
        val orientations = mutableSetOf<Int>()
        for (rotation in listOf(android.view.Surface.ROTATION_0, android.view.Surface.ROTATION_90)) {
            if (rotation == android.view.Surface.ROTATION_0) device.setOrientationNatural() else device.setOrientationLeft()
            compose.waitUntil(15_000) { device.displayRotation == rotation }
            val landscape = device.displayWidth > device.displayHeight
            val expected = if (landscape) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT
            compose.waitUntil(15_000) { compose.activity.resources.configuration.orientation == expected }
            orientations += expected
            if (exists("mistake-pane-questions")) compose.onNodeWithTag("mistake-pane-questions").performScrollTo().performClick()
            compose.onNodeWithTag("mistake-questions").performScrollToNode(hasTestTag("answer-q1"))
            val field = compose.onNodeWithTag("answer-q1").performScrollTo().assertIsDisplayed()
            val bounds = field.fetchSemanticsNode().boundsInWindow
            assertTrue(device.click(bounds.center.x.toInt(), bounds.center.y.toInt()))
            compose.waitUntil(10_000) { ViewCompat.getRootWindowInsets(compose.activity.window.decorView)?.isVisible(WindowInsetsCompat.Type.ime()) == true }
            field.performTextReplacement(if (landscape) "landscape retained" else "portrait retained")
            field.assertIsDisplayed(); screenshot(if (landscape) "landscape-keyboard" else "portrait-keyboard")
            field.performImeAction()
            compose.onNodeWithTag("mistake-submit").performScrollTo().assertIsDisplayed().assertHasClickAction().performClick()
            compose.onNodeWithTag("mistake-submit-confirm").assertIsDisplayed()
            compose.onNodeWithText("继续检查").performClick()
            // Reopen the current question from a retained passage pane on the next rotation.
            if (exists("mistake-pane-passage")) compose.onNodeWithTag("mistake-pane-passage").performScrollTo().performClick()
        }
        assertEquals(setOf(Configuration.ORIENTATION_LANDSCAPE, Configuration.ORIENTATION_PORTRAIT), orientations)
        runBlocking { app.preferences.setTheme("light") }
    }
}
