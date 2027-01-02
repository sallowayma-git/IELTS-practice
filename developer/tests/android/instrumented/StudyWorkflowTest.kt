package org.ielts.evo.android

import android.content.res.Configuration
import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.view.View
import android.widget.TextView
import androidx.compose.ui.semantics.*
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ApplicationProvider
import androidx.test.espresso.Espresso.onView
import androidx.test.espresso.UiController
import androidx.test.espresso.ViewAction
import androidx.test.espresso.action.*
import androidx.test.espresso.matcher.ViewMatchers.*
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.*
import java.io.File
import java.time.Instant
import java.time.ZoneId
import java.util.regex.Pattern
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.hamcrest.Matchers.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

/** Each stage is invoked in a new process by run_study_workflow_checks.py, on emulators only. */
class StudyWorkflowTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val reading get() = ViewModelProvider(compose.activity)[EvoViewModel::class.java]
    private val dictation get() = ViewModelProvider(compose.activity)[DictationViewModel::class.java]
    private val provider = Uri.parse("content://org.ielts.evo.android.debug.test.backup-control")
    private fun file(name: String) = File(app.filesDir, "study-$name")
    private fun snapshot() = runBlocking { app.backups.capture() }
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    private fun waitFor(tag: String) = compose.waitUntil(40_000) { exists(tag) }
    private fun click(tag: String) {
        val node = compose.onNodeWithTag(tag)
        if (generateSequence(node.fetchSemanticsNode().parent) { it.parent }.any { it.config.contains(SemanticsActions.ScrollBy) }) node.performScrollTo()
        node.assertIsDisplayed().performClick()
    }
    private fun start() {
        waitFor("library-list")
        val args = InstrumentationRegistry.getArguments()
        assertEquals(args.getString("studyFont")!!.toFloat(), compose.activity.resources.configuration.fontScale, .02f)
    }
    private fun checkpoint(name: String) { file("$name.json").writeText(EvoJson.encodeToString(snapshot())) }
    private fun expected(name: String) = EvoJson.decodeFromString<BackupSnapshot>(file("$name.json").readText())
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) { runCatching { capture("failure-${description.methodName}") } }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    private fun capture(name: String) {
        compose.waitForIdle(); android.os.SystemClock.sleep(300)
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        File(directory, "study-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }; image.recycle()
        device.dumpWindowHierarchy(File(directory, "study-$name.xml"))
    }
    private fun openSet() {
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-sets")); click("library-sets")
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-practice-set-02")); click("open-practice-set-02")
        waitFor("set-passage-1")
    }
    private fun questions() {
        if (exists("pane-questions") && reading.state.value.session?.draft?.pane != "questions") click("pane-questions")
        waitFor("question-list")
    }
    private fun questionAction(tag: String) { compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag(tag)); click(tag) }
    private fun passage(index: Int) {
        click("set-passage-$index")
        var previous: List<Int>? = null
        var stableSince = 0L
        compose.waitUntil(10_000) {
            val current = compose.runOnUiThread {
                val view = compose.activity.window.decorView
                ViewCompat.getRootWindowInsets(view)?.takeUnless { it.isVisible(WindowInsetsCompat.Type.ime()) }
                    ?.let { listOf(view.width, view.height, it.getInsets(WindowInsetsCompat.Type.ime()).bottom) }
            }
            val now = SystemClock.uptimeMillis()
            if (current == null || current != previous) { previous = current; stableSince = now }
            // The pane tab moves out of the controls scroller after the IME closes.
            current != null && now - stableSince >= 350
        }
        questions()
    }
    private fun completeFortyAnswers() {
        for (index in 1..3) {
            passage(index)
            val asset = reading.state.value.session!!.asset
            for (question in asset.questions) {
                val answer = if (asset.id == "p2-high-235" && question.id == "q1") "retained incorrect answer"
                    else question.correctAnswers.first()
                when {
                    question.control == "text" -> {
                        val tag = "answer-${question.id}"
                        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag(tag))
                        compose.onNodeWithTag(tag).performScrollTo().assertIsDisplayed().performTextReplacement(answer)
                        compose.onNodeWithTag(tag).performImeAction()
                    }
                    question.options.size > 4 -> {
                        questionAction("answer-${question.id}")
                        val option = "option-${question.id}-$answer"
                        compose.onNodeWithTag("choice-list").performScrollToNode(hasTestTag(option))
                        click(option)
                    }
                    else -> questionAction("option-${question.id}-$answer")
                }
            }
        }
    }
    private fun rotate() {
        device.setOrientationLeft()
        compose.waitUntil(20_000) { device.displayRotation == android.view.Surface.ROTATION_90 &&
            compose.activity.resources.configuration.orientation == if (device.displayWidth > device.displayHeight) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT }
    }

    @Test fun prepareReading() {
        start(); app.database.clearAllTables()
        runBlocking { app.preferences.setTheme(InstrumentationRegistry.getArguments().getString("studyTheme")!!) }
        openSet(); questions(); questionAction("option-q1-FALSE")
        click("pause"); passage(2)
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("answer-q1"))
        compose.onNodeWithTag("answer-q1").performTextReplacement("retained incorrect answer")
        compose.onNodeWithTag("answer-q1").performImeAction()
        passage(3)
        val answer = reading.state.value.session!!.asset.questions.first().correctAnswers.first()
        questionAction("option-q1-$answer")
        compose.activityRule.scenario.recreate(); waitFor("set-passage-3")
        passage(2)
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("answer-q1"))
        compose.onNodeWithTag("answer-q1").assertTextContains("retained incorrect answer")
        capture("reading-resume")
        compose.onNodeWithTag("practice-elapsed").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.LiveRegion))
        compose.onNodeWithTag("save-status").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.LiveRegion))
        click("leave-practice"); waitFor("library-list")
        val saved = snapshot(); assertEquals(1, saved.setDrafts.size); assertTrue(saved.setAttempts.isEmpty())
        val draft = EvoJson.decodeFromString<SetDraft>(saved.setDrafts.single().draftJson)
        assertEquals(3, draft.answeredCount); assertTrue(draft.manuallyPaused)
        checkpoint("reading")
    }

    @Test fun resumeReviewCaptureAndStartDictation() {
        start(); assertEquals(expected("reading"), snapshot()); openSet(); completeFortyAnswers()
        click("submit-practice"); compose.onNodeWithTag("submit-message").assertTextContains("已答 40 / 40", substring = true)
        click("confirm-submit"); waitFor("set-review-score")
        compose.onNodeWithTag("set-review-score").assertTextEquals("39 / 40")
        compose.onNodeWithTag("set-review-score").assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
        val original = snapshot().setAttempts.single()
        click("review-history"); waitFor("nav-MISTAKES"); click("nav-MISTAKES"); waitFor("mistake-list")
        val row = runBlocking { app.mistakes.mistakes.first().single { it.entry.assetId == "p2-high-235" && it.entry.unitId == "q1" } }
        val title = row.entry.original(row.source).asset.title + " · Q14"
        val matcher = hasTestTag("mistake-item") and hasText(title)
        compose.onNodeWithTag("mistake-list").performScrollToNode(matcher); compose.onNode(matcher).performClick()
        waitFor("mistake-retry"); click("mistake-retry"); waitFor("mistake-submit")
        if (exists("mistake-pane-questions")) click("mistake-pane-questions")
        compose.onNodeWithTag("mistake-questions").performScrollToNode(hasTestTag("answer-q1"))
        compose.onNodeWithTag("answer-q1").performTextReplacement("Siberian polecat")
        compose.onNodeWithTag("answer-q1").performImeAction()
        click("mistake-pause")
        compose.onNodeWithTag("mistake-elapsed").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.LiveRegion))
        compose.onNodeWithTag("mistake-save-state").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.LiveRegion))
        rotate(); capture("mistake-landscape")
        click("mistake-submit"); click("mistake-submit-confirm"); waitFor("mistake-result")
        compose.onNodeWithTag("mistake-result").performScrollTo().assertIsDisplayed().assertTextContains("1 / 1", substring = true)
        compose.onNodeWithTag("mistake-result").assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
        assertEquals(original, snapshot().setAttempts.single())
        click("mistake-back"); waitFor("mistake-retry"); click("mistake-back"); waitFor("mistake-list")
        click("nav-HISTORY"); click("records-history-tab"); waitFor("history-list")
        val history = runBlocking { app.repository.history.first().single() }
        compose.onNodeWithTag("history-list").performScrollToNode(hasTestTag("history-${history.key}"))
        compose.onNodeWithTag("history-${history.key}").performScrollTo().performClick(); waitFor("set-review-score")
        click("review-set-passage-1"); click("review-toggle-passage"); waitFor("passage-list")
        val asset = reading.state.value.review!!.asset
        val context = lookupFromPassage(asset)
        compose.onNodeWithTag("vocabulary-dialog").assert(SemanticsMatcher.expectValue(SemanticsProperties.PaneTitle, "离线查词"))
        compose.onNodeWithTag("dictionary-query").performTextReplacement("example"); waitFor("dictionary-sense-0")
        click("dictionary-sense-0"); click("vocabulary-save"); waitFor("vocabulary-detail-word")
        val entry = runBlocking { app.vocabulary.entries.first().single() }
        assertEquals(context, entry.contexts.single()); assertEquals("example", entry.word)
        capture("vocabulary-context"); click("vocabulary-close"); click("review-history"); waitFor("nav-VOCABULARY")
        click("nav-VOCABULARY"); click("vocabulary-dictation-tab"); waitFor("dictation-new"); click("dictation-new")
        compose.waitUntil(40_000) { dictation.state.value.voice != null && !dictation.state.value.busy }
        click("dictation-mode-10"); click("dictation-start"); waitFor("dictation-input")
        compose.onAllNodesWithText("example", substring = true).assertCountEquals(0)
        compose.onNodeWithTag("dictation-input").performTextReplacement("saved before restart")
        click("dictation-pause"); capture("dictation-interrupted")
        // The large-font input can scroll the lazy header out of composition.
        compose.onNodeWithTag("dictation-list").performScrollToNode(hasTestTag("dictation-back"))
        click("dictation-back"); waitFor("dictation-new")
        click("nav-SETTINGS"); waitFor("settings-list")
        checkpoint("dictation")
        assertEquals(original, snapshot().setAttempts.single())
        assertEquals(1, snapshot().reviewAttempts.size); assertEquals(1, snapshot().dictationDrafts.size)
    }

    private fun lookupFromPassage(asset: ReadingAsset): VocabularyContextSnapshot {
        val index = asset.passage.indexOfFirst { it.kind == "paragraph" && it.text.length > 80 }
        compose.onNodeWithTag("passage-list").performScrollToIndex(index)
        val action = GeneralClickAction(Tap.LONG, CoordinatesProvider { view ->
            val text = view as TextView; val line = text.layout.getLineForOffset(3); val origin = IntArray(2).also(text::getLocationOnScreen)
            floatArrayOf(origin[0] + text.totalPaddingLeft + text.layout.getPrimaryHorizontal(3),
                origin[1] + text.totalPaddingTop + (text.layout.getLineTop(line) + text.layout.getLineBottom(line)) / 2f)
        }, Press.FINGER)
        val target = onView(withTagValue(equalTo<Any>("native-passage-block-$index")))
        target.perform(object : ViewAction {
            override fun getConstraints() = allOf(isDisplayed(), isAssignableFrom(TextView::class.java))
            override fun getDescription() = "Select a real passage word and open offline lookup"
            override fun perform(controller: UiController, view: View) = action.perform(controller, view)
        })
        var context: VocabularyContextSnapshot? = null
        target.check { view, _ -> val text = view as TextView; context = VocabularyContextSnapshot.capture(asset, index, text.selectionStart, text.selectionEnd) }
        if (!device.wait(Until.hasObject(By.text("查词")), 5_000)) device.findObject(By.desc("More options"))?.click()
        clickStableSelectionAction("查词") { exists("dictionary-query") }; waitFor("dictionary-query")
        return requireNotNull(context)
    }

    private fun statistics() {
        click("nav-HISTORY"); click("records-statistics-tab"); waitFor("statistics-list")
        compose.onNodeWithTag("statistics-list").performScrollToNode(hasTestTag("statistics-total"))
        compose.onNodeWithTag("statistics-total").assertIsDisplayed()
        for ((tag, text) in listOf("reading" to "单篇完成 0 次 · 整套完成 1 次", "review" to "已提交独立复习 1 次",
            "vocabulary" to "当前保留收藏 1 条", "dictation" to "完成 1 轮 · 1 词次")) {
            compose.onNodeWithTag("statistics-list").performScrollToNode(hasTestTag("statistics-$tag"))
            compose.onNodeWithTag("statistics-$tag").assert(hasAnyDescendant(hasText(text, substring = true)))
        }
        val stats = runBlocking { LearningStatisticsCalculator.calculate(app.statistics.facts.first(), StatisticsRange.ALL, Instant.now(), ZoneId.of("UTC")) }
        assertEquals(1, stats.setCount); assertEquals(40.0, stats.reading.total, 0.0)
        assertEquals(39.0, stats.reading.correct, 0.0); assertEquals(1.0, stats.review.correct, 0.0); assertEquals(1.0, stats.dictation.correct, 0.0)
        assertEquals(0, stats.unfinishedReading.count + stats.unfinishedReview.count + stats.unfinishedDictation.count)
        capture("statistics")
    }
    private fun settingsAction(tag: String) { compose.onNodeWithTag("settings-list").performScrollToNode(hasTestTag(tag)); click(tag) }
    private fun status(tag: String, text: String) = compose.waitUntil(30_000) {
        compose.onAllNodes(hasTestTag(tag) and hasText(text, substring = true)).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    }
    private fun picker() = compose.waitUntil(20_000) { device.hasObject(By.pkg(Pattern.compile(".*documentsui"))) }
    private fun systemClick(selector: BySelector) {
        repeat(5) {
            device.waitForIdle()
            val bounds = try { device.wait(Until.findObject(selector), 2_000)?.visibleBounds }
                catch (_: StaleObjectException) { null }
            if (bounds != null && !bounds.isEmpty) {
                assertTrue(device.click(bounds.centerX(), bounds.centerY()))
                return
            }
        }
        error("System control did not settle: $selector")
    }
    private fun importBackup(bytes: ByteArray) {
        app.contentResolver.call(provider, "import", null, Bundle().apply { putByteArray("bytes", bytes) })
        settingsAction("backup-restore"); picker(); selectBackupDocument(device, By.text("P3-02 test backup.zip")); waitFor("restore-preview")
    }

    @Test fun resumeDictationAndRestore() {
        start(); assertEquals(expected("dictation"), snapshot())
        click("nav-VOCABULARY"); click("vocabulary-dictation-tab"); waitFor("dictation-new")
        val draft = runBlocking { app.dictation.drafts.first().single() }
        compose.onNodeWithTag("dictation-list").performScrollToNode(hasTestTag("dictation-draft-${draft.id}"))
        compose.onNode(hasText("继续练习") and hasAnyAncestor(hasTestTag("dictation-draft-${draft.id}"))).performClick()
        waitFor("dictation-input"); compose.onNodeWithTag("dictation-input").assertTextContains("saved before restart")
        compose.onNodeWithTag("dictation-elapsed").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.LiveRegion))
        compose.onNodeWithTag("dictation-save-state").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.LiveRegion))
        click("dictation-pause"); compose.onNodeWithTag("dictation-input").performTextReplacement(" EXAMPLE ")
        click("dictation-play"); compose.waitUntil(40_000) { dictation.state.value.draft?.current?.plays == 1 && !dictation.state.value.busy }
        click("dictation-submit"); waitFor("dictation-result"); compose.onNodeWithTag("dictation-score").assertTextEquals("1 / 1 正确")
        compose.onNodeWithTag("dictation-score").assert(SemanticsMatcher.expectValue(SemanticsProperties.LiveRegion, LiveRegionMode.Polite))
        assertEquals("com.reecedunn.espeak", runBlocking { app.dictation.attempts.first().single().draft.current.voice!!.engine })
        capture("dictation-result"); statistics()
        click("nav-SETTINGS"); waitFor("settings-list"); val before = snapshot()
        checkpoint("complete")
        app.contentResolver.call(provider, "reset", null, null)
        settingsAction("backup-export"); picker()
        if (!device.hasObject(By.text("EVO backup tests"))) systemClick(By.desc(Pattern.compile("Show roots|Open navigation drawer", Pattern.CASE_INSENSITIVE)))
        systemClick(By.text("EVO backup tests")); systemClick(By.text(Pattern.compile("save", Pattern.CASE_INSENSITIVE)))
        status("backup-status", "已保存并验证")
        val uri = Uri.parse(requireNotNull(app.contentResolver.call(provider, "result", null, null)!!.getString("uri")))
        val bytes = app.contentResolver.openInputStream(uri)!!.use { it.readBytes() }; file("export.zip").writeBytes(bytes)
        assertEquals(before, snapshot())
        importBackup(bytes); settingsAction("restore-review-confirm"); click("restore-confirm-cancel"); settingsAction("restore-cancel")
        assertEquals(before, snapshot())
        click("nav-LIBRARY"); openSet(); click("pause"); click("leave-practice"); waitFor("library-list")
        assertEquals(1, snapshot().setDrafts.size)
        click("nav-SETTINGS"); importBackup(bytes); settingsAction("restore-review-confirm"); click("restore-confirm")
        status("restore-status", "已完整恢复"); assertEquals(before, snapshot())
        capture("restored"); statistics(); click("nav-SETTINGS"); checkpoint("restored")
    }

    @Test fun verifyRestoredRestart() {
        start(); assertEquals(expected("complete"), snapshot()); assertEquals(expected("restored"), snapshot())
        statistics(); rotate(); statistics()
        click("nav-SETTINGS"); assertEquals(expected("complete"), snapshot())
        capture("restored-restart")
    }
}
