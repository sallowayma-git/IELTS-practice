package org.ielts.evo.android

import android.content.res.Configuration
import android.graphics.Bitmap
import android.os.SystemClock
import android.text.InputType
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import java.io.File
import org.ielts.evo.android.ui.EvoViewModel

/** Runs only through the disposable-emulator runner; real tablets use the manual kit. */
class ReadingAdaptationTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) {
            runCatching { screenshot("failure-${description.methodName}") }
            runCatching {
                File(app.getExternalFilesDir(null), "screenshots/failure-${description.methodName}-state.txt").writeText(
                    "busy=${ui.busy}, jump=${ui.jumpSerial}, ime=${imeVisible()}\n${ui.session?.draft}\n" +
                        compose.onRoot().printToString())
            }
        }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val profile get() = InstrumentationRegistry.getArguments().getString("adaptationProfile", "phone")
    private fun resumedActivity() = androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance()
        .getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED)
        .filterIsInstance<MainActivity>().singleOrNull()
    private val ui get() = compose.runOnUiThread {
        ViewModelProvider(requireNotNull(resumedActivity()))[EvoViewModel::class.java].state.value
    }
    private fun draft(id: String) = runBlocking { app.repository.openDraft(id).draft }
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private data class WindowState(val orientation: Int, val width: Int, val height: Int, val ime: Boolean, val imeBottom: Int)
    private fun windowState() = compose.runOnUiThread {
        resumedActivity()?.let { activity ->
            val view = activity.window.decorView
            ViewCompat.getRootWindowInsets(view)?.let { insets ->
                WindowState(activity.resources.configuration.orientation, view.width, view.height,
                    insets.isVisible(WindowInsetsCompat.Type.ime()), insets.getInsets(WindowInsetsCompat.Type.ime()).bottom)
            }
        }
    }
    private fun imeVisible() = windowState()?.ime == true
    private fun waitForIme(visible: Boolean) {
        var previous: WindowState? = null
        var stableSince = 0L
        compose.waitUntil(10_000) {
            val current = windowState()
            if (current == null || current.ime != visible) {
                previous = null
                false
            } else {
                val now = SystemClock.uptimeMillis()
                if (current != previous) { previous = current; stableSince = now }
                // IME visibility changes before its resize animation is finished.
                // Require stable measured insets/window bounds before the next tap.
                now - stableSince >= 350
            }
        }
        compose.waitForIdle()
    }

    @Before fun prepare() {
        app.database.clearAllTables()
        runBlocking { app.preferences.setTheme("light") }
        rotate(false)
        compose.waitUntil(20_000) { exists("library-list") }
        val expectedFont = InstrumentationRegistry.getArguments().getString("expectedFontScale")?.toFloat()
        expectedFont?.let { assertEquals(it, app.resources.configuration.fontScale, .02f) }
    }

    private fun rotate(landscape: Boolean) {
        if (landscape) device.setOrientationLeft() else device.setOrientationNatural()
        val expected = if (landscape) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT
        compose.waitUntil(15_000) {
            windowState()?.orientation == expected &&
                (if (landscape) device.displayWidth > device.displayHeight else device.displayHeight > device.displayWidth)
        }
        compose.waitForIdle()
        SystemClock.sleep(500)
    }

    private fun screenshot(name: String, settle: Boolean = true) {
        if (settle) { compose.waitForIdle(); SystemClock.sleep(500) }
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        File(directory, "adaptation-$profile-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }

    private fun open(query: String, id: String) {
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-search"))
        val search = compose.onNodeWithTag("library-search").performScrollTo().assertIsDisplayed()
        // Enter through the system input path, as a user's touchscreen tap does.
        // Compose's direct View injection does not establish WindowManager touch
        // mode, and Instrumentation.setInTouchMode is not effective on every API.
        val bounds = search.fetchSemanticsNode().boundsInWindow
        assertTrue(device.click(bounds.center.x.toInt(), bounds.center.y.toInt()))
        waitForIme(true)
        compose.onNodeWithTag("library-search").performTextReplacement(query)
        compose.onNodeWithTag("library-search").performImeAction()
        waitForIme(false)
        assertInputFinished("library-search", query)
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-$id"))
        compose.onNodeWithTag("open-$id").performScrollTo().assertIsDisplayed().assertIsEnabled().performClick()
        compose.waitUntil(10_000) { exists("submit-practice") }
    }

    private fun questions() {
        val switching = exists("pane-questions") && ui.session?.draft?.pane != "questions"
        if (switching) clickPane("pane-questions")
        compose.waitUntil(10_000) { exists("question-list") && !ui.busy && (!switching || ui.session?.draft?.pane == "questions") }
        compose.waitForIdle()
    }

    private fun assertInputFinished(tag: String, value: String) {
        compose.onNodeWithTag(tag).assertIsEnabled().assertTextContains(value)
        // Before Android 9 the platform can immediately assign initial focus
        // again after clearFocus, including in touch mode. Require the finished
        // input and hidden IME on every API; require no focus where supported.
        // The following real tap/navigation still has to work on API 26.
        if (android.os.Build.VERSION.SDK_INT >= 28) compose.onNodeWithTag(tag).assertIsNotFocused()
    }

    private fun finishAnswerFromIme() {
        // Check the native contract that an installed keyboard receives. A
        // semantics-only IME action can pass while a multiline EditorInfo makes
        // an OEM keyboard offer Return instead of Done (HONOR/Baidu tablet).
        compose.runOnUiThread {
            val view = requireNotNull(requireNotNull(resumedActivity()).currentFocus)
            val editor = EditorInfo()
            val connection = requireNotNull(view.onCreateInputConnection(editor))
            try {
                assertEquals(EditorInfo.IME_ACTION_DONE, editor.imeOptions and EditorInfo.IME_MASK_ACTION)
                assertEquals("Short answers must not request a multiline keyboard", 0,
                    editor.inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE)
                assertEquals(0, editor.imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION)
                assertTrue(connection.performEditorAction(EditorInfo.IME_ACTION_DONE))
            } finally {
                connection.closeConnection()
            }
        }
    }

    private fun clickPane(tag: String) {
        val tab = compose.onNodeWithTag(tag)
        val inControls = compose.onAllNodes(hasTestTag(tag) and hasAnyAncestor(hasTestTag("practice-controls")))
            .fetchSemanticsNodes().isNotEmpty()
        if (inControls) {
            // Exercise the actual clipped viewport: semantic scroll-to can leave a
            // tab outside the visible controls region on API 26 with the IME open.
            var swipes = 0
            while (!tab.isDisplayed() && swipes++ < 12) {
                compose.onNodeWithTag("practice-controls").performTouchInput { swipeUp() }
                compose.waitForIdle()
            }
        }
        tab.assertIsDisplayed().assertIsEnabled().performClick()
    }

    private fun reveal(tag: String) {
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag(tag))
        compose.onNodeWithTag(tag).performScrollTo().assertIsDisplayed()
    }

    private fun jump(id: String, asset: String) {
        compose.onNodeWithTag("question-jumps").performScrollTo()
        compose.onNodeWithTag("question-jumps").performScrollToNode(hasTestTag("jump-$id"))
        compose.onNodeWithTag("jump-$id").performClick()
        compose.waitUntil(10_000) { draft(asset).currentQuestionId == id && !imeVisible() && !ui.busy && ui.jumpSerial == 0L }
        waitForIme(false)
        compose.waitForIdle()
        compose.waitUntil(10_000) { ui.savedRevision == ui.session!!.draft.revision }
    }

    private fun leave() {
        compose.onNodeWithTag("leave-practice").performScrollTo().performClick()
        compose.waitUntil(10_000) { exists("library-list") }
    }

    @Test fun keyboardAndRotationKeepInputReachable() {
        val asset = "p2-high-235"
        open("ferret", asset)
        questions()
        for (landscape in listOf(false, true)) {
            rotate(landscape)
            questions()
            reveal("answer-q1")
            val answer = if (landscape) "landscape answer" else "portrait answer"
            compose.onNodeWithTag("answer-q1").performClick().performTextReplacement(answer)
            waitForIme(true)
            compose.waitUntil(10_000) { compose.onNodeWithTag("answer-q1").isDisplayed() }
            compose.onNodeWithTag("answer-q1").assertIsDisplayed().assertTextContains(answer)
            screenshot("${if (landscape) "landscape" else "portrait"}-keyboard")
            if (!exists("dual-pane")) {
                clickPane("pane-passage")
                compose.waitUntil(10_000) { !imeVisible() && !ui.busy && exists("passage-list") && draft(asset).pane == "passage" }
                waitForIme(false)
                assertEquals(listOf(answer), draft(asset).answers["q1"])
                questions()
                reveal("answer-q1")
                compose.onNodeWithTag("answer-q1").assertTextContains(answer).assertIsEnabled().performClick()
                compose.onNodeWithTag("answer-q1").assertIsFocused()
                waitForIme(true)
            }
            // Back must dismiss the IME before leaving the practice screen.
            device.pressBack()
            waitForIme(false)
            compose.onNodeWithTag("submit-practice").performScrollTo().assertIsDisplayed()
            reveal("answer-q1")
            compose.onNodeWithTag("answer-q1").performClick()
            waitForIme(true)
            finishAnswerFromIme()
            waitForIme(false)
            assertInputFinished("answer-q1", answer)
            compose.waitUntil(10_000) { draft(asset).answers["q1"] == listOf(answer) }
            compose.onNodeWithTag("answer-q1").performClick()
            waitForIme(true)
            jump("q13", asset)
            compose.onNodeWithTag("question-q13").assertIsDisplayed()
            reveal("mark-q13")
            compose.onNodeWithTag("mark-q13").performClick()
            compose.waitUntil(10_000) { "q13" in draft(asset).marked }
            compose.activityRule.scenario.recreate()
            compose.waitUntil(10_000) { exists("question-list") }
            compose.onNodeWithTag("question-q13").assertIsDisplayed()
            assertEquals(listOf(answer), draft(asset).answers["q1"])
            assertTrue("q13" in draft(asset).marked)
            reveal("mark-q13")
            compose.onNodeWithTag("mark-q13").performClick()
            compose.onNodeWithTag("submit-practice").performScrollTo().performClick()
            compose.onNodeWithTag("confirm-submit").assertIsDisplayed()
            compose.onNodeWithTag("submit-message").performTouchInput { swipeUp() }
            screenshot("${if (landscape) "landscape" else "portrait"}-submit-confirmation")
            compose.onNodeWithText("继续作答").performClick()
            jump("q1", asset)
        }
        reveal("answer-q1")
        compose.onNodeWithTag("answer-q1").performClick().performTextReplacement("rotation in progress")
        waitForIme(true)
        rotate(false)
        questions()
        reveal("answer-q1")
        compose.onNodeWithTag("answer-q1").assertTextContains("rotation in progress")
        compose.onNodeWithTag("answer-q1").performClick()
        waitForIme(true)
        finishAnswerFromIme()
        waitForIme(false)
        compose.onNodeWithTag("submit-practice").performScrollTo().performClick()
        compose.onNodeWithTag("confirm-submit").assertIsDisplayed()
        screenshot("submit-confirmation")
        compose.onNodeWithTag("confirm-submit").performClick()
        compose.waitUntil(10_000) { exists("review-score") }
        compose.onNodeWithTag("review-history").performClick()
        compose.onNodeWithTag("records-history-tab").performClick()
        compose.onNodeWithTag("history-list").assertIsDisplayed()
    }

    @Test fun tableAndSharedQuestionNavigationSurviveRotation() {
        open("Development of Plastics", "p1-medium-20")
        questions()
        jump("q7", "p1-medium-20")
        compose.onNodeWithTag("question-q7").assertIsDisplayed()
        reveal("answer-q7")
        compose.onNodeWithTag("answer-q7").performClick()
        waitForIme(true)
        compose.onNodeWithTag("answer-q7").performTextReplacement("foam")
        finishAnswerFromIme()
        waitForIme(false)
        rotate(true)
        questions()
        reveal("answer-q7")
        compose.onNodeWithTag("answer-q7").assertTextContains("foam")
        screenshot("landscape-table-answer")
        leave()
        open("Should space", "p2-high-14")
        questions()
        jump("q1", "p2-high-14")
        reveal("answer-q1")
        compose.onNodeWithTag("answer-q1").performClick()
        compose.onNodeWithTag("choice-list").performScrollToNode(hasTestTag("option-q1-vi"))
        compose.onNodeWithTag("option-q1-vi").assertIsDisplayed()
        screenshot("landscape-heading-options")
        compose.onNodeWithTag("option-q1-vi").performClick()
        rotate(false)
        questions()
        reveal("answer-q1")
        compose.onNodeWithTag("answer-q1").assertTextContains("vi", substring = true)
        leave()
        rotate(true)
        open("Whale Culture", "p3-high-15")
        questions()
        val group = runBlocking { app.repository.assets().single { it.id == "p3-high-15" }.groups.single { it.sharedSelection } }
        for (question in group.questions) {
            jump(question.id, "p3-high-15")
            compose.onNodeWithTag("shared-${group.id}").assertIsDisplayed()
        }
        val option = group.options.first().value
        reveal("shared-${group.id}-$option")
        compose.onNodeWithTag("shared-${group.id}-$option").performClick()
        rotate(false)
        questions()
        reveal("shared-${group.id}-$option")
        compose.onNodeWithTag("shared-${group.id}-$option").assertIsSelected()
        screenshot("shared-selection-restored")
    }

    @Test fun widthAndKeyboardTransitionsKeepBothPanePositions() {
        assertTrue(profile in setOf("boundary", "physical-tablet", "physical-tablet-large-font"))
        open("Rubber", "p1-high-24")
        compose.onNodeWithTag("dual-pane").assertDoesNotExist()
        compose.onNodeWithTag("passage-list").performScrollToIndex(3)
        compose.waitUntil(10_000) { draft("p1-high-24").passageIndex == 3 }
        val passage = draft("p1-high-24").let { it.passageIndex to it.passageOffset }
        questions()
        jump("q7", "p1-high-24")
        compose.onNodeWithTag("question-q7").assertIsDisplayed()
        val question = draft("p1-high-24").let { it.questionIndex to it.questionOffset }
        rotate(true)
        compose.onNodeWithTag("dual-pane").assertExists()
        if (profile.startsWith("physical-tablet")) {
            val density = compose.runOnUiThread { requireNotNull(resumedActivity()).resources.displayMetrics.density }
            val window = compose.onNodeWithTag("practice-window").fetchSemanticsNode().boundsInRoot
            val controls = compose.onNodeWithTag("practice-controls").fetchSemanticsNode().boundsInRoot
            assertEquals("Native 280 dpi tablet window width", 2000f / 1.75f, window.width / density, 2f)
            assertTrue("Match the physical tablet's short landscape window", window.height / density in 580f..660f)
            assertTrue("Exercise the former remaining-height rejection", (window.height - controls.height) / density < 480f)
            val passageBounds = compose.onNodeWithTag("passage-list").fetchSemanticsNode().boundsInRoot
            val questionBounds = compose.onNodeWithTag("question-list").fetchSemanticsNode().boundsInRoot
            assertTrue("Both reading areas must be side by side", passageBounds.right <= questionBounds.left)
        }
        compose.onNodeWithTag("passage-list").assertIsDisplayed()
        compose.onNodeWithTag("question-q7").assertIsDisplayed()
        assertEquals(passage.first, draft("p1-high-24").passageIndex)
        assertEquals(question.first, draft("p1-high-24").questionIndex)
        screenshot("wide-both-panes")
        rotate(false)
        compose.onNodeWithTag("dual-pane").assertDoesNotExist()
        compose.onNodeWithTag("question-q7").assertIsDisplayed()
        compose.onNodeWithTag("pane-passage").performClick()
        compose.waitUntil(10_000) { exists("passage-list") }
        assertEquals(passage, draft("p1-high-24").let { it.passageIndex to it.passageOffset })
        leave()
        rotate(true)
        open("ferret", "p2-high-235")
        // Opening a fresh wide draft leaves its compact-pane preference on passage.
        compose.onNodeWithTag("dual-pane").assertExists()
        assertEquals("passage", draft("p2-high-235").pane)
        reveal("answer-q1")
        compose.onNodeWithTag("answer-q1").performClick().performTextReplacement("wide keyboard")
        waitForIme(true)
        compose.waitUntil(10_000) { compose.onNodeWithTag("answer-q1").isDisplayed() }
        compose.onNodeWithTag("dual-pane").assertDoesNotExist()
        assertEquals("questions", draft("p2-high-235").pane)
        compose.onNodeWithTag("answer-q1").assertIsDisplayed().assertTextContains("wide keyboard")
        compose.onNodeWithTag("answer-q1").assertIsFocused()
        screenshot("wide-keyboard")
        finishAnswerFromIme()
        waitForIme(false)
        compose.onNodeWithTag("dual-pane").assertExists()
    }
}
