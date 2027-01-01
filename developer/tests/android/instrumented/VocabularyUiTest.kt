package org.ielts.evo.android

import android.graphics.Bitmap
import android.view.View
import android.widget.TextView
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.core.app.ApplicationProvider
import androidx.test.espresso.Espresso.onView
import androidx.test.espresso.UiController
import androidx.test.espresso.ViewAction
import androidx.test.espresso.action.*
import androidx.test.espresso.matcher.ViewMatchers.*
import androidx.test.espresso.matcher.RootMatchers.isDialog
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.*
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import org.hamcrest.Matchers.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class VocabularyUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val reading get() = ViewModelProvider(compose.activity)[EvoViewModel::class.java]
    private val vocabulary get() = ViewModelProvider(compose.activity)[VocabularyViewModel::class.java]
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) { runCatching { screenshot("failure-${description.methodName}") } }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    private fun waitFor(tag: String) = compose.waitUntil(30_000) { exists(tag) }
    private fun click(tag: String) { compose.onNodeWithTag(tag).performScrollTo().performClick() }
    @Before fun prepare() {
        app.database.clearAllTables()
        waitFor("library-list")
    }
    private fun screenshot(name: String) {
        android.os.SystemClock.sleep(500)
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "vocabulary-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }; image.recycle()
    }
    private fun custom(word: String) {
        compose.onNodeWithTag("vocabulary-search-open").performClick(); waitFor("dictionary-query")
        compose.onNodeWithTag("dictionary-query").performTextReplacement(word)
        waitFor("dictionary-missing"); click("vocabulary-custom"); waitFor("vocabulary-meaning")
    }
    @Test fun collectionEditingSearchAndConfirmedDeletionPersistAcrossRecreation() {
        compose.onNodeWithTag("nav-VOCABULARY").performClick()
        custom("zzzz-evo-custom")
        compose.onNodeWithTag("vocabulary-meaning").performTextReplacement("用户释义，保留逗号")
        compose.onNodeWithTag("vocabulary-note").performScrollTo().performTextReplacement("旋转保留输入 😀")
        compose.activityRule.scenario.recreate(); waitFor("vocabulary-meaning")
        compose.onNodeWithTag("vocabulary-note").assertTextContains("旋转保留输入 😀")
        compose.onNodeWithTag("vocabulary-save").performClick(); waitFor("vocabulary-detail-word")
        compose.onNodeWithTag("vocabulary-detail-meaning").assertTextEquals("用户释义，保留逗号")
        click("vocabulary-edit"); compose.onNodeWithTag("vocabulary-word").performTextReplacement("zzzz-evo-renamed")
        compose.onNodeWithTag("vocabulary-save").performClick(); waitFor("vocabulary-detail-word")
        compose.onNodeWithTag("vocabulary-detail-word").assertTextEquals("zzzz-evo-renamed")
        click("vocabulary-delete"); compose.onNodeWithTag("vocabulary-cancel-delete").performClick()
        assertEquals(1, runBlocking { app.vocabulary.entries.first().size })
        screenshot("saved-detail")
        compose.onNodeWithTag("vocabulary-close").performClick(); compose.onNodeWithTag("vocabulary-saved-tab").performClick()
        compose.onNodeWithTag("vocabulary-filter").performTextReplacement("renamed")
        val id = runBlocking { app.vocabulary.entries.first().single().id }
        compose.onNodeWithTag("vocabulary-entry-$id").performScrollTo().performClick(); waitFor("vocabulary-delete")
        click("vocabulary-delete"); compose.onNodeWithTag("vocabulary-confirm-delete").performClick()
        compose.waitUntil(10_000) { !exists("vocabulary-dialog") }
        assertTrue(runBlocking { app.vocabulary.entries.first().isEmpty() })
    }

    private fun selected(asset: ReadingAsset, archived: Boolean = false): VocabularyContextSnapshot {
        val block = asset.passage.indexOfFirst { it.kind == "paragraph" && it.text.length > 80 }
        compose.onNodeWithTag(if (archived) "archived-passage-list" else "passage-list").performScrollToIndex(block)
        val action = GeneralClickAction(Tap.LONG, CoordinatesProvider { view ->
            val text = view as TextView; val line = text.layout.getLineForOffset(3)
            val origin = IntArray(2).also(text::getLocationOnScreen)
            floatArrayOf(origin[0] + text.totalPaddingLeft + text.layout.getPrimaryHorizontal(3),
                origin[1] + text.totalPaddingTop + (text.layout.getLineTop(line) + text.layout.getLineBottom(line)) / 2f)
        }, Press.FINGER)
        val matched = onView(withTagValue(equalTo<Any>("native-passage-block-$block")))
        val match = if (archived) matched.inRoot(isDialog()) else matched
        match.perform(object : ViewAction {
            override fun getConstraints() = allOf(isDisplayed(), isAssignableFrom(TextView::class.java))
            override fun getDescription() = "Long press passage for the native lookup action"
            override fun perform(controller: UiController, view: View) = action.perform(controller, view)
        })
        var expected: VocabularyContextSnapshot? = null
        match.check { view, _ -> val text = view as TextView
            expected = VocabularyContextSnapshot.capture(asset, block, text.selectionStart, text.selectionEnd) }
        var menu = device.wait(Until.findObject(By.text("查词")), 5_000)
        if (menu == null) { device.findObject(By.desc("More options"))?.click(); menu = device.wait(Until.findObject(By.text("查词")), 5_000) }
        assertNotNull("Native selection must expose lookup", menu); clickStableSelectionAction("查词"); waitFor("dictionary-query")
        assertEquals(expected, vocabulary.state.value.context)
        compose.onNodeWithTag("vocabulary-close").performClick()
        return expected!!
    }
    @Test fun nativeLookupWorksInSingleSetHistoryMistakesAndArchivedPassagesWithoutChangingAnswers() {
        compose.runOnIdle { reading.open("p1-high-24") }; waitFor("passage-list")
        compose.runOnIdle { reading.togglePause() }
        val single = reading.state.value.session!!
        val context = selected(single.asset)
        assertEquals(single.draft.answers, reading.state.value.session!!.draft.answers)
        assertEquals(single.draft.currentQuestionId, reading.state.value.session!!.draft.currentQuestionId)
        assertTrue(reading.state.value.session!!.draft.manuallyPaused)
        val old = single.asset.copy(title = "Archived vocabulary source", passage = single.asset.passage.map { it.copy(text = it.text + " Archived.") })
        runBlocking { app.annotations.create(old, AnnotationContent.anchor(old, 0, 0, 3), "old", "vocabulary-old-note") }
        compose.runOnIdle { ViewModelProvider(compose.activity)[AnnotationViewModel::class.java].apply { openPanel(); chooseVersion(AnnotationContent.versionId(old)) } }
        waitFor("archived-passage-list"); selected(old, archived = true)
        compose.onNodeWithTag("annotations-close").performClick()
        compose.runOnIdle { reading.openSet(reading.state.value.sets.first().definition.id) }; waitFor("set-passage-1")
        if (!exists("passage-list")) compose.runOnIdle { reading.pane("passage") }
        waitFor("passage-list"); selected(reading.state.value.session!!.asset)
        val attempt = runBlocking { app.repository.submit(app.repository.openDraft("p2-high-235").draft) }
        compose.runOnIdle { reading.review(attempt.id) }; waitFor("review-toggle-passage")
        compose.onNodeWithTag("review-toggle-passage").performClick(); waitFor("passage-list"); selected(attempt.asset)
        val mistake = runBlocking { app.mistakes.mistakes.first().first() }
        compose.runOnIdle { reading.navigate(Screen.MISTAKES); ViewModelProvider(compose.activity)[MistakeReviewViewModel::class.java].open(mistake.entry.id) }
        waitFor("mistake-pane-passage"); click("mistake-pane-passage"); waitFor("passage-list"); selected(mistake.entry.original(mistake.source).asset)
        compose.runOnIdle { vocabulary.lookup(context); vocabulary.query("example") }
        waitFor("dictionary-sense-0"); click("dictionary-sense-0"); compose.onNodeWithTag("vocabulary-save").performClick(); waitFor("vocabulary-detail-word")
        assertEquals(context, runBlocking { app.vocabulary.entries.first().single().contexts.single() })
        screenshot("native-context")
    }

    @Test fun vocabularyControlsRemainReachableWithKeyboardRotationDarkAndConfiguredFont() {
        InstrumentationRegistry.getArguments().getString("expectedFontScale")?.toFloat()?.let { assertEquals(it, app.resources.configuration.fontScale, .02f) }
        runBlocking { app.preferences.setTheme("dark") }
        compose.onNodeWithTag("nav-VOCABULARY").performClick(); custom("zzzz-evo-layout")
        for (rotation in listOf(android.view.Surface.ROTATION_0, android.view.Surface.ROTATION_90)) {
            val previousActivity = compose.activity
            val previousRotation = device.displayRotation
            if (rotation == android.view.Surface.ROTATION_0) device.setOrientationNatural() else device.setOrientationLeft()
            compose.waitUntil(15_000) { device.displayRotation == rotation }
            val orientation = if (device.displayWidth > device.displayHeight)
                android.content.res.Configuration.ORIENTATION_LANDSCAPE else android.content.res.Configuration.ORIENTATION_PORTRAIT
            // The display can rotate before API 26 recreates its Activity. Wait
            // for the replacement hierarchy before locating or clicking a field.
            compose.waitUntil(15_000) {
                val activity = compose.activity
                (previousRotation == rotation || activity !== previousActivity) &&
                    activity.resources.configuration.orientation == orientation &&
                    activity.lifecycle.currentState == androidx.lifecycle.Lifecycle.State.RESUMED && exists("vocabulary-meaning")
            }
            val field = compose.onNodeWithTag("vocabulary-meaning").performScrollTo()
            field.performClick()
            compose.waitUntil(10_000) {
                var shown = false
                onView(androidx.test.espresso.matcher.ViewMatchers.isRoot()).inRoot(isDialog()).check { view, _ ->
                    shown = ViewCompat.getRootWindowInsets(view)?.isVisible(WindowInsetsCompat.Type.ime()) == true
                }
                shown
            }
            field.performTextReplacement("orientation $rotation retained"); field.assertIsDisplayed()
            compose.onNodeWithTag("vocabulary-save").assertIsDisplayed().assertHasClickAction()
            screenshot(if (rotation == 0) "portrait-keyboard" else "landscape-keyboard")
            device.pressBack()
        }
        compose.onNodeWithTag("vocabulary-save").performClick(); waitFor("vocabulary-detail-word")
        click("vocabulary-delete"); compose.onNodeWithTag("vocabulary-cancel-delete").assertIsDisplayed().performClick()
        runBlocking { app.preferences.setTheme("light") }
    }
}
