package org.ielts.evo.android

import android.content.res.Configuration
import android.graphics.Bitmap
import android.view.KeyEvent
import androidx.compose.ui.semantics.*
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** Automated semantics and real key events; these results do not stand in for TalkBack listening. */
class StudyAccessibilityTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val dictation get() = ViewModelProvider(compose.activity)[DictationViewModel::class.java]
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    private fun waitFor(tag: String) = compose.waitUntil(30_000) { exists(tag) }
    private fun click(tag: String) {
        val node = compose.onNodeWithTag(tag)
        if (generateSequence(node.fetchSemanticsNode().parent) { it.parent }.any { it.config.contains(SemanticsActions.ScrollBy) }) node.performScrollTo()
        node.assertIsDisplayed().performClick()
    }
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) { runCatching { capture("failure-${description.methodName}") } }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    @Before fun prepare() {
        waitFor("library-list")
        val args = InstrumentationRegistry.getArguments()
        assertEquals(args.getString("studyFont")!!.toFloat(), compose.activity.resources.configuration.fontScale, .02f)
        runBlocking { app.preferences.setTheme(args.getString("studyTheme")!!) }
    }
    private fun capture(name: String) {
        compose.waitForIdle(); android.os.SystemClock.sleep(300)
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        File(directory, "study-accessibility-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }; bitmap.recycle()
        device.dumpWindowHierarchy(File(directory, "study-accessibility-$name.xml"))
    }

    @Test fun keyboardReachesNavigationAndLookupExposesNamedPaneAndMissingResult() {
        var focused = false
        for (index in 0..60) {
            device.pressKeyCode(KeyEvent.KEYCODE_TAB); compose.waitForIdle()
            focused = compose.onNodeWithTag("nav-VOCABULARY").fetchSemanticsNode().config.getOrElse(SemanticsProperties.Focused) { false }
            if (focused) break
        }
        assertTrue("Vocabulary must be reachable using a hardware Tab key", focused)
        device.pressKeyCode(KeyEvent.KEYCODE_ENTER); waitFor("vocabulary-screen")
        click("vocabulary-lookup-tab"); click("vocabulary-search-open"); waitFor("dictionary-query")
        compose.onNodeWithTag("vocabulary-dialog").assert(SemanticsMatcher.expectValue(SemanticsProperties.PaneTitle, "离线查词"))
        compose.onNodeWithTag("dictionary-query").performTextReplacement("zzzz-p407-unlisted")
        waitFor("dictionary-missing")
        compose.onNodeWithTag("dictionary-missing").assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
        capture("keyboard-and-lookup"); click("vocabulary-close")
        compose.onNodeWithTag("nav-VOCABULARY").assertIsSelected()
    }

    @Test fun voiceChoicesStayReachableSelectedAndNamedAcrossRotation() {
        click("nav-VOCABULARY"); click("vocabulary-dictation-tab"); waitFor("dictation-new"); click("dictation-new")
        compose.waitUntil(40_000) { !dictation.state.value.busy && !dictation.state.value.catalog?.voices.isNullOrEmpty() }
        click("dictation-voices"); waitFor("dictation-voice-list")
        for (rotation in listOf(android.view.Surface.ROTATION_0, android.view.Surface.ROTATION_90)) {
            if (rotation == 0) device.setOrientationNatural() else device.setOrientationLeft()
            compose.waitUntil(20_000) { device.displayRotation == rotation &&
                compose.activity.resources.configuration.orientation == if (device.displayWidth > device.displayHeight) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT }
            waitFor("dictation-voice-list")
            val voice = dictation.state.value.catalog!!.voices.last()
            val tag = "dictation-voice-${voice.name}"
            compose.onNodeWithTag("dictation-voice-list").performScrollToNode(hasTestTag(tag))
            compose.onNodeWithTag(tag).assertIsDisplayed().assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.RadioButton)).performClick()
            compose.onNodeWithTag(tag).assertIsSelected().assert(hasText(voice.name, substring = true))
            compose.onNodeWithTag("dictation-voice-close").assertIsDisplayed().assertHasClickAction()
            capture("voices-$rotation")
        }
        click("dictation-voice-close"); waitFor("dictation-start")
    }
}
