package org.ielts.evo.android

import android.graphics.Bitmap
import android.content.res.Configuration
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class DictationUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val model get() = ViewModelProvider(compose.activity)[DictationViewModel::class.java]
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    private fun waitFor(tag: String) = compose.waitUntil(40_000) { exists(tag) }
    private fun click(tag: String) { compose.onNodeWithTag(tag).performScrollTo().performClick() }
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) { runCatching { screenshot("failure-${description.methodName}") } }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    @Before fun prepare() {
        app.database.clearAllTables(); waitFor("library-list")
        runBlocking { app.preferences.setTheme("system") }
        compose.waitUntil(10_000) { ViewModelProvider(compose.activity)[EvoViewModel::class.java].state.value.theme == "system" }
        InstrumentationRegistry.getArguments().getString("dictationFont")?.let {
            assertEquals(it.toFloat(), compose.activity.resources.configuration.fontScale, .01f)
        }
        InstrumentationRegistry.getArguments().getString("dictationNight")?.let {
            val night = compose.activity.resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK
            assertEquals(if (it == "yes") android.content.res.Configuration.UI_MODE_NIGHT_YES else android.content.res.Configuration.UI_MODE_NIGHT_NO, night)
        }
        runBlocking { app.vocabulary.collect(dictationVocabulary("secret-word", "仅反馈可见的释义"), app.database.operations.generation.value) }
        compose.onNodeWithTag("nav-VOCABULARY").performClick()
        compose.onNodeWithTag("vocabulary-dictation-tab").performClick(); waitFor("dictation-new")
    }
    private fun screenshot(name: String) {
        android.os.SystemClock.sleep(500)
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "dictation-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }; image.recycle()
    }
    private fun start() {
        click("dictation-new")
        compose.waitUntil(40_000) { !model.state.value.busy && model.state.value.voice != null }
        click("dictation-mode-10"); click("dictation-start"); waitFor("dictation-input")
    }
    private fun play() {
        click("dictation-play"); compose.waitUntil(40_000) { model.state.value.draft?.current?.plays == 1 && !model.state.value.busy }
    }
    private fun rotate(landscape: Boolean) {
        if (landscape) device.setOrientationLeft() else device.setOrientationNatural()
        val expected = if (landscape) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT
        compose.waitUntil(15_000) { compose.activity.resources.configuration.orientation == expected }
        compose.waitForIdle(); waitFor("dictation-input")
    }
    private fun keyboard() {
        var previous = -1
        var stableSince = 0L
        compose.waitUntil(10_000) {
            val insets = ViewCompat.getRootWindowInsets(compose.activity.window.decorView)
            val bottom = insets?.getInsets(WindowInsetsCompat.Type.ime())?.bottom ?: 0
            val now = android.os.SystemClock.uptimeMillis()
            if (bottom != previous) { previous = bottom; stableSince = now }
            insets?.isVisible(WindowInsetsCompat.Type.ime()) == true && bottom >
                insets.getInsets(WindowInsetsCompat.Type.systemBars()).bottom + 100 * compose.activity.resources.displayMetrics.density &&
                now - stableSince >= 350
        }
    }
    private fun tapInput() {
        val field = compose.onNodeWithTag("dictation-input").performScrollTo().assertIsDisplayed()
        val bounds = field.fetchSemanticsNode().boundsInWindow
        assertTrue(device.click(bounds.center.x.toInt(), bounds.center.y.toInt()))
        keyboard()
    }
    @Test fun keyboardRotationDarkAndLargeTextKeepAnswerHiddenUntilCommittedResult() {
        start()
        compose.onNodeWithTag("dictation-submit").assertIsNotEnabled()
        compose.onNodeWithTag("dictation-play").assertHasClickAction()
        compose.onNodeWithTag("dictation-unknown").assertIsNotEnabled()
        compose.onAllNodesWithText("secret-word", substring = true).assertCountEquals(0)
        compose.onAllNodesWithText("仅反馈可见的释义", substring = true).assertCountEquals(0)
        tapInput(); compose.onNodeWithTag("dictation-input").performTextReplacement("my input")
        keyboard(); screenshot("keyboard")
        rotate(true)
        compose.onNodeWithTag("dictation-play").performScrollTo().assertIsDisplayed().assertHasClickAction()
        compose.onNodeWithTag("dictation-submit").performScrollTo().assertIsDisplayed().assertHasClickAction()
        tapInput()
        keyboard(); compose.onNodeWithTag("dictation-input").assertTextContains("my input"); screenshot("landscape")
        rotate(false); compose.activityRule.scenario.recreate(); waitFor("dictation-input")
        compose.onNodeWithTag("dictation-input").assertTextContains("my input")
        compose.onNodeWithTag("dictation-input").performTextReplacement(" SECRET-WORD "); device.pressBack()
        play(); click("dictation-submit"); waitFor("dictation-result")
        compose.onNodeWithTag("dictation-score").assertTextEquals("1 / 1 正确")
        compose.onNodeWithTag("dictation-original").performScrollTo().assertTextEquals("原答案：secret-word")
        screenshot("result")
        val saved = runBlocking { app.dictation.attempts.first().single() }
        assertEquals(" SECRET-WORD ", saved.draft.current.input)
        assertEquals("com.reecedunn.espeak", saved.draft.current.voice!!.engine)
    }
    @Test fun manualSearchSelectionAndMultipleRoundsSaveIndependently() {
        runBlocking { app.vocabulary.collect(dictationVocabulary("another", "另一个"), app.database.operations.generation.value) }
        click("dictation-new"); compose.waitUntil(40_000) { !model.state.value.busy }
        click("dictation-filter"); compose.onNodeWithTag("dictation-filter").performTextReplacement("secret")
        device.pressBack(); compose.onNodeWithText("全选当前筛选结果").performScrollTo().performClick()
        click("dictation-start"); waitFor("dictation-input")
        compose.onNodeWithTag("dictation-input").performTextReplacement("first round"); device.pressBack()
        click("dictation-back"); waitFor("dictation-new")
        start(); compose.onNodeWithTag("dictation-input").performTextReplacement("second round"); device.pressBack()
        click("dictation-back"); waitFor("dictation-new")
        val drafts = runBlocking { app.dictation.drafts.first { it.size == 2 } }
        assertEquals(setOf("first round", "second round"), drafts.map { it.current.input }.toSet())
        screenshot("rounds")
        compose.onNodeWithTag("dictation-draft-${drafts.first().id}").performScrollTo()
        compose.runOnIdle { model.requestDelete(DictationDeletion(draft = drafts.first())) }
        compose.onNodeWithText("保留").performClick(); assertEquals(2, runBlocking { app.dictation.drafts.first().size })
        compose.runOnIdle { model.requestDelete(DictationDeletion(draft = drafts.first())) }
        compose.onNodeWithTag("dictation-confirm-delete").performClick()
        compose.waitUntil(10_000) { model.state.value.drafts.size == 1 }
        assertEquals(drafts.last().id, runBlocking { app.dictation.drafts.first().single().id })
    }
}
