package org.ielts.evo.android

import android.graphics.Bitmap
import android.view.View
import android.widget.TextView
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.espresso.Espresso.onView
import androidx.test.espresso.UiController
import androidx.test.espresso.ViewAction
import androidx.test.espresso.action.*
import androidx.test.espresso.matcher.ViewMatchers.withTagValue
import androidx.test.espresso.matcher.ViewMatchers.isAssignableFrom
import androidx.test.espresso.matcher.ViewMatchers.isDisplayed
import androidx.test.espresso.matcher.ViewMatchers.isRoot
import androidx.test.espresso.matcher.RootMatchers.isDialog
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.hamcrest.Matchers.equalTo
import org.hamcrest.Matchers.allOf
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class AnnotationUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    @get:Rule(order = 1) val failureEvidence = object : org.junit.rules.TestWatcher() {
        private var diagnosticTimer: java.util.Timer? = null
        override fun starting(description: org.junit.runner.Description) {
            // Capture from a separate thread: an idle wait can itself be the
            // blocked operation, so failure callbacks may never be reached.
            diagnosticTimer = java.util.Timer("annotation-diagnostics", true).apply {
                schedule(object : java.util.TimerTask() {
                    override fun run() {
                        runCatching {
                            val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
                            val stacks = Thread.getAllStackTraces().entries.sortedBy { it.key.name }
                                .joinToString("\n\n") { (thread, stack) ->
                                    "${thread.name} (${thread.state})\n" + stack.joinToString("\n") { "    at $it" }
                                }
                            File(folder, "annotation-slow-${description.methodName}-threads.txt")
                                .writeText("Captured at ${java.time.Instant.now()} after 90 seconds\n\n$stacks")
                            screenshot("annotation-slow-${description.methodName}", false)
                        }
                    }
                }, 90_000)
            }
        }
        override fun failed(error: Throwable, description: org.junit.runner.Description) {
            runCatching { screenshot("annotation-failure-${description.methodName}", false) }
        }
        override fun finished(description: org.junit.runner.Description) {
            diagnosticTimer?.cancel()
            diagnosticTimer = null
        }
    }
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val asset get() = runBlocking { app.repository.assets().single { it.id == "p1-high-24" } }
    private fun notes() = runBlocking { app.annotations.annotations(AnnotationContent.versionId(asset)).first() }

    @Before fun prepare() {
        app.database.clearAllTables()
        runBlocking { app.preferences.setTheme("light") }
        compose.waitUntil(20_000) { compose.onAllNodesWithTag("library-list").fetchSemanticsNodes().isNotEmpty() }
    }

    private fun screenshot(name: String, wait: Boolean = true) {
        if (wait) {
            compose.waitForIdle()
            // Compose idleness does not wait for the system compositor's dialog,
            // IME and rotation surfaces. Allow those frames to reach the display
            // before collecting visual evidence; behavior uses explicit assertions.
            android.os.SystemClock.sleep(500)
            compose.waitForIdle()
        }
        val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot().let { bitmap ->
            File(folder, "$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
            bitmap.recycle()
        }
    }

    private fun open() {
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-search"))
        compose.onNodeWithTag("library-search").performScrollTo().performTextReplacement("Rubber")
        compose.onNodeWithTag("library-search").performImeAction()
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-${asset.id}"))
        compose.onNodeWithTag("open-${asset.id}").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("passage-list").fetchSemanticsNodes().isNotEmpty() }
    }

    private fun coordinates(offset: (TextView) -> Int, handle: Boolean = false) = CoordinatesProvider { view ->
        val text = view as TextView
        val index = offset(text)
        val layout = text.layout
        val line = layout.getLineForOffset(index)
        val origin = IntArray(2).also(text::getLocationOnScreen)
        val density = text.resources.displayMetrics.density
        floatArrayOf(origin[0] + text.totalPaddingLeft + layout.getPrimaryHorizontal(index) + if (handle) 8 * density else 0f,
            origin[1] + text.totalPaddingTop + if (handle) layout.getLineBottom(line) + 12 * density else (layout.getLineTop(line) + layout.getLineBottom(line)) / 2f)
    }

    /** Real long press, platform handle drag and floating menu; no repository shortcut. */
    private fun nativeAction(action: ViewAction) = object : ViewAction {
        override fun getConstraints() = allOf(isDisplayed(), isAssignableFrom(TextView::class.java))
        override fun getDescription() = action.description
        override fun perform(controller: UiController, view: View) = action.perform(controller, view)
    }

    private fun selectWithNativeMenu(drag: Boolean = false) {
        val block = asset.passage.indexOfFirst { it.kind == "paragraph" && it.text.length > 80 }
        compose.onNodeWithTag("passage-list").performScrollToIndex(block)
        val view = onView(withTagValue(equalTo<Any>("native-passage-block-$block")))
        view.perform(nativeAction(GeneralClickAction(Tap.LONG, coordinates({ 3 }), Press.FINGER)))
        var originalEnd = 0
        view.check { selected, _ -> originalEnd = (selected as TextView).selectionEnd; assertTrue(originalEnd > selected.selectionStart) }
        if (drag) {
            view.perform(nativeAction(GeneralSwipeAction(Swipe.SLOW, coordinates({ it.selectionEnd }, true), coordinates({ 35 }, true), Press.FINGER)))
            view.check { selected, _ -> assertTrue("The native end handle must change the range", (selected as TextView).selectionEnd != originalEnd) }
        }
        // Let multiple timer recompositions occur while a real platform selection is active.
        var selectedRange = 0 to 0
        view.check { selected, _ -> (selected as TextView).let { selectedRange = it.selectionStart to it.selectionEnd } }
        Thread.sleep(1200)
        view.check { selected, _ -> (selected as TextView).let { assertEquals(selectedRange, it.selectionStart to it.selectionEnd) } }
        screenshot(if (drag) "annotation-native-dragged-selection" else "annotation-native-selection", false)
        // Newer platforms host the floating toolbar in a remote surface outside
        // Espresso's app view tree. Click the real system menu through UI Automator.
        val menuItem = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
            .wait(Until.findObject(By.text("添加批注")), 10_000)
        assertNotNull("The native toolbar must expose Add annotation", menuItem)
        clickStableSelectionAction("添加批注")
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("annotation-note").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("annotation-note").assertExists()
    }

    private fun writeNote(text: String) {
        focusNote()
        compose.onNodeWithTag("annotation-note").performTextReplacement(text)
        compose.onNodeWithTag("annotation-note").assertTextContains(text)
    }
    private fun focusNote() {
        compose.onNodeWithTag("annotation-note").performScrollTo().performClick()
        compose.waitUntil(10_000) {
            var shown = false
            onView(isRoot()).inRoot(isDialog()).check { view, _ ->
                shown = androidx.core.view.ViewCompat.getRootWindowInsets(view)
                    ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) == true
            }
            shown
        }
    }
    private fun save() {
        compose.onNodeWithTag("annotation-save").assertIsDisplayed().performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("annotation-note").fetchSemanticsNodes().isEmpty() }
    }
    private fun panel(archived: Boolean = false) {
        compose.onNodeWithTag(if (archived) "archived-annotations-open" else "annotations-open").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("annotations-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("annotations-list").assertIsDisplayed()
    }
    private fun resumedActivity() = androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance()
        .getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED)
        .filterIsInstance<MainActivity>().singleOrNull()

    private fun rotateEditor(orientation: Int) {
        val landscape = orientation == android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
        val expected = if (landscape) android.content.res.Configuration.ORIENTATION_LANDSCAPE else android.content.res.Configuration.ORIENTATION_PORTRAIT
        val previous = compose.runOnUiThread { requireNotNull(resumedActivity()) }
        val changes = previous.resources.configuration.orientation != expected
        compose.runOnUiThread { previous.requestedOrientation = orientation }
        awaitWindowRotation(expected, if (changes) previous else null)
        compose.waitUntil(10_000) {
            // Configuration changes precede Activity replacement and the new
            // dialog surface. Require the actual editor layout to rotate too.
            val bounds = compose.onAllNodesWithTag("annotation-dialog").fetchSemanticsNodes().singleOrNull()?.boundsInRoot
            // The rule's activity getter calls ActivityScenario.onActivity and
            // waitForIdleSync. Do not nest that unbounded idle wait in a poll
            // while Activity replacement and Compose frames are being driven.
            val actual = compose.runOnUiThread {
                resumedActivity()?.resources?.configuration?.orientation
            }
            actual == expected && bounds != null &&
                if (landscape) bounds.width > bounds.height else bounds.height > bounds.width
        }
        compose.onNodeWithTag("annotation-note").assertTextContains("Native selection note")
        compose.onNodeWithTag("annotation-save").assertIsDisplayed()
    }

    private fun awaitWindowRotation(expected: Int, previous: MainActivity?) {
        var stableSince = 0L
        var lastWindow: Triple<MainActivity, Int, Int>? = null
        compose.waitUntil(15_000) {
            // Fetching semantics starts Espresso's global idle loop. Let the
            // replacement Activity finish laying out first, so that loop cannot
            // attach to a disappearing Compose root during configuration change.
            val window = compose.runOnUiThread {
                resumedActivity()?.takeIf { activity ->
                    activity !== previous && activity.resources.configuration.orientation == expected &&
                        activity.window.decorView.let { view ->
                            view.isAttachedToWindow && !view.isLayoutRequested &&
                                if (expected == android.content.res.Configuration.ORIENTATION_LANDSCAPE)
                                    view.width > view.height else view.height > view.width
                        }
                }?.let { Triple(it, it.window.decorView.width, it.window.decorView.height) }
            }
            if (window == null) { lastWindow = null; false } else {
                val now = android.os.SystemClock.uptimeMillis()
                if (window != lastWindow) { lastWindow = window; stableSince = now }
                now - stableSince >= 500
            }
        }
    }

    private fun rowAction(tag: String) {
        compose.onNodeWithTag("annotations-list").performScrollToNode(hasTestTag(tag))
        compose.onNodeWithTag(tag).performClick()
    }

    @Test fun nativeSelectionEditingRecreationAndHistoryShareOneAnnotation() {
        open()
        selectWithNativeMenu(drag = true)
        writeNote("Native selection note")
        compose.activityRule.scenario.recreate()
        compose.onNodeWithTag("annotation-note").assertTextContains("Native selection note")
        screenshot("annotation-editor-phone")
        rotateEditor(android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE)
        screenshot("annotation-editor-phone-landscape")
        rotateEditor(android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT)
        save()
        compose.waitUntil(10_000) { notes().size == 1 }
        val note = notes().single()
        AnnotationContent.validate(asset, note.anchor)
        panel(); screenshot("annotation-list-phone")
        rowAction("annotation-locate-${note.id}")
        compose.onNodeWithTag("passage-list").assertIsDisplayed()
        screenshot("annotation-highlight-phone")
        compose.onNodeWithTag("submit-practice").performClick()
        compose.onNodeWithTag("confirm-submit").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("review-score").fetchSemanticsNodes().isNotEmpty() }
        val attempt = runBlocking { app.repository.attempt(app.repository.history.first().single().id) }
        compose.onNodeWithTag("review-toggle-passage").performClick()
        panel(); rowAction("annotation-edit-${note.id}")
        writeNote("Edited from history"); save()
        assertEquals("Edited from history", notes().single().note)
        assertEquals(attempt, runBlocking { app.repository.attempt(attempt.id) })
        compose.onNodeWithTag("annotations-close").performClick()
        compose.onNodeWithTag("review-toggle-passage").performClick()
        compose.onNodeWithTag("review-list").performScrollToNode(hasTestTag("practice-again"))
        compose.onNodeWithTag("practice-again").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("passage-list").fetchSemanticsNodes().isNotEmpty() }
        panel()
        compose.onNodeWithText("Edited from history").assertExists()
        rowAction("annotation-delete-${note.id}")
        compose.onNodeWithTag("annotation-confirm-delete").performClick()
        compose.waitUntil(10_000) { notes().isEmpty() }
        compose.onNodeWithText("暂无批注。长按原文选择词句，再选择“添加批注”。").assertExists()
        assertEquals(attempt, runBlocking { app.repository.attempt(attempt.id) })
    }

    @Test fun archivedVersionCanBeRevisitedWithoutReplacingTheDraft() {
        val old = asset.copy(title = "Earlier Rubber", source = asset.source.copy(sha256 = "0".repeat(64)),
            passage = listOf(ContentBlock(text = "Earlier passage text remains available after the catalog changes.")))
        val note = runBlocking { app.annotations.create(old, AnnotationContent.anchor(old, 0, 0, 7), "Archived note", "archived") }
        open()
        val before = runBlocking { app.repository.openDraft(asset.id) }
        panel()
        compose.onNodeWithTag("annotation-versions").performClick()
        compose.onNodeWithTag("annotation-version-${note.versionId}").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("archived-passage-list").fetchSemanticsNodes().isNotEmpty() }
        screenshot("annotation-archived-version")
        panel(archived = true); rowAction("annotation-edit-${note.id}")
        writeNote("Updated archived note"); save()
        compose.onNodeWithTag("annotations-close").performClick()
        compose.onNodeWithTag("passage-list").assertIsDisplayed()
        val after = runBlocking { app.repository.openDraft(asset.id) }
        assertEquals(before.asset, after.asset)
        assertEquals(before.draft.id, after.draft.id)
        assertTrue(notes().isEmpty())
        assertEquals("Updated archived note", runBlocking { app.annotations.annotations(note.versionId).first().single().note })
    }

    private fun appearanceFlow(name: String, dark: Boolean) {
        if (dark) runBlocking { app.preferences.setTheme("dark") }
        open(); selectWithNativeMenu()
        writeNote("A note with the keyboard visible. 批注在大字号下仍可保存。")
        screenshot("annotation-$name-editor")
        compose.onNodeWithTag("annotation-save").assertIsDisplayed()
        save()
        compose.waitUntil(10_000) { notes().size == 1 }
        screenshot("annotation-$name-highlight")
        panel(); screenshot("annotation-$name-list")
        rowAction("annotation-edit-${notes().single().id}")
        writeNote("Changed, then discarded")
        compose.onNodeWithTag("annotations-close").performClick()
        compose.onNodeWithTag("annotation-discard").performClick()
        assertFalse(notes().single().note.contains("discarded"))
    }
    @Test fun darkAppearanceKeepsHighlightsAndEditorReadable() = appearanceFlow("dark-phone", true)
    @Test fun largeFontKeepsAnnotationActionsAboveKeyboard() {
        assertTrue(app.resources.configuration.fontScale >= 1.99f)
        appearanceFlow("large-font", true)
    }

    @Test fun annotationEditorWorksInBothOrientations() {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        val profile = InstrumentationRegistry.getArguments().getString("adaptationProfile", "phone")
        try {
            device.setOrientationNatural()
            compose.waitUntil(15_000) { device.displayHeight > device.displayWidth }
            open()
            selectWithNativeMenu()
            writeNote("Adaptation note retained across orientation changes")
            for (dark in listOf(false, true)) {
                runBlocking { app.preferences.setTheme(if (dark) "dark" else "light") }
                for (landscape in listOf(false, true)) {
                    val expected = if (landscape) android.content.res.Configuration.ORIENTATION_LANDSCAPE else android.content.res.Configuration.ORIENTATION_PORTRAIT
                    val previous = compose.runOnUiThread { requireNotNull(resumedActivity()) }
                    val recreate = previous.resources.configuration.orientation != expected
                    if (landscape) device.setOrientationLeft() else device.setOrientationNatural()
                    awaitWindowRotation(expected, if (recreate) previous else null)
                    compose.waitUntil(15_000) {
                        if (landscape) device.displayWidth > device.displayHeight else device.displayHeight > device.displayWidth
                    }
                    compose.waitUntil(10_000) { compose.onAllNodesWithTag("annotation-note").fetchSemanticsNodes().isNotEmpty() }
                    compose.waitForIdle()
                    android.os.SystemClock.sleep(500)
                    compose.onNodeWithTag("annotation-note").assertTextContains("Adaptation note retained across orientation changes")
                    focusNote()
                    compose.onNodeWithTag("annotation-save").assertIsDisplayed()
                    screenshot("$profile-${if (dark) "dark" else "light"}-${if (landscape) "landscape" else "portrait"}-keyboard")
                }
            }
            save()
            assertEquals("Adaptation note retained across orientation changes", notes().single().note)
        } catch (error: Throwable) {
            runCatching { screenshot("$profile-annotation-orientation-failure") }
            throw error
        } finally {
            device.setOrientationNatural()
            device.unfreezeRotation()
            runBlocking { app.preferences.setTheme("light") }
        }
    }
    @Test fun wideWindowSupportsNativeAnnotations() {
        assertTrue(app.resources.configuration.screenWidthDp >= 840)
        appearanceFlow("tablet", false)
        compose.onNodeWithTag("annotations-close").performClick()
        runBlocking { app.preferences.setTheme("dark") }
        screenshot("annotation-tablet-dark")
    }
}
