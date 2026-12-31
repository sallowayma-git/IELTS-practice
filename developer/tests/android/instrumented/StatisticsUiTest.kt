package org.ielts.evo.android

import android.graphics.Bitmap
import android.content.res.Configuration
import android.os.SystemClock
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class StatisticsUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private fun exists(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    private fun waitFor(tag: String) = compose.waitUntil(30_000) { exists(tag) }
    private fun reveal(tag: String) { compose.onNodeWithTag("statistics-list").performScrollToNode(hasTestTag(tag)) }
    private fun screenshot(name: String) {
        compose.waitForIdle()
        SystemClock.sleep(500)
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "statistics-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }; bitmap.recycle()
    }
    @get:Rule(order = 1) val evidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) { runCatching { screenshot("failure-${description.methodName}") } }
        override fun finished(description: org.junit.runner.Description) { device.setOrientationNatural(); device.unfreezeRotation() }
    }
    @Before fun prepare() {
        app.database.clearAllTables(); runBlocking { seedBackupFixture(app.database, fourteenTableFixture()) }
        waitFor("library-list")
    }
    @Test fun defaultStatisticsRangesHistoryScrollRotationAndAllDateClearRemainAccessible() {
        compose.onNodeWithTag("nav-HISTORY").performClick(); waitFor("statistics-total")
        compose.onNodeWithTag("statistics-range-ALL").assertIsSelected()
        screenshot("overview")
        reveal("statistics-reading")
        compose.onNodeWithTag("statistics-reading").assert(hasAnyDescendant(hasText("单篇完成 1 次 · 整套完成 1 次")))
        reveal("statistics-unfinished")
        compose.onNodeWithTag("statistics-unfinished").assertExists(); screenshot("unfinished")
        reveal("statistics-rules"); compose.onNodeWithTag("statistics-rules").performClick()
        reveal("statistics-rules-content"); screenshot("rules")
        compose.activityRule.scenario.recreate(); waitFor("statistics-rules-content")
        compose.onNodeWithTag("statistics-rules-content").assertIsDisplayed()
        compose.onNodeWithTag("nav-SETTINGS").performClick(); compose.onNodeWithTag("nav-HISTORY").performClick()
        waitFor("statistics-rules-content"); compose.onNodeWithTag("statistics-rules-content").assertIsDisplayed()
        reveal("statistics-range-SEVEN_DAYS"); compose.onNodeWithTag("statistics-range-SEVEN_DAYS").performClick()
        compose.onNodeWithTag("records-history-tab").performClick(); waitFor("history-list")
        compose.activityRule.scenario.recreate(); waitFor("history-list")
        compose.onNodeWithTag("records-statistics-tab").performClick()
        compose.onNodeWithTag("statistics-range-SEVEN_DAYS").assertIsSelected()
        val orientations = mutableSetOf<Int>()
        for (rotation in listOf(android.view.Surface.ROTATION_0, android.view.Surface.ROTATION_90)) {
            if (rotation == android.view.Surface.ROTATION_0) device.setOrientationNatural() else device.setOrientationLeft()
            compose.waitUntil(15_000) { device.displayRotation == rotation }
            // The retained wide-window profile has a landscape natural display.
            val landscape = device.displayWidth > device.displayHeight
            val expected = if (landscape) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT
            compose.waitUntil(15_000) { compose.activity.resources.configuration.orientation == expected }
            orientations += expected
            reveal("statistics-range-SEVEN_DAYS"); compose.onNodeWithTag("statistics-range-SEVEN_DAYS").assertIsSelected()
            reveal("statistics-reading"); compose.onNodeWithTag("statistics-reading").assertIsDisplayed()
            val cardWidth = compose.onNodeWithTag("statistics-reading").fetchSemanticsNode().boundsInRoot.width
            val listWidth = compose.onNodeWithTag("statistics-list").fetchSemanticsNode().boundsInRoot.width
            assertTrue("Statistics cards must not form more than two columns", cardWidth * 3 > listWidth)
            screenshot(if (landscape) "landscape" else "portrait")
        }
        assertEquals(setOf(Configuration.ORIENTATION_PORTRAIT, Configuration.ORIENTATION_LANDSCAPE), orientations)
        reveal("statistics-clear-lookup"); compose.onNodeWithTag("statistics-clear-lookup").performClick()
        compose.onNode(hasText("包含当前日期筛选以外的数据", substring = true)).assertExists()
        compose.onNodeWithTag("statistics-confirm-clear").performClick()
        compose.waitUntil(10_000) { runBlocking { app.database.vocabularyStudyDao().records().none { it.kind == "lookup" } } }
        assertEquals(1, runBlocking { app.database.vocabularyStudyDao().records().size })
        assertEquals(1, runBlocking { app.database.vocabularyDao().backup().size })
    }

    @Test fun visibleVocabularyOwnsTimeAcrossBackgroundAndRotationWhileReadingStaysPaused() {
        val reading = ViewModelProvider(compose.activity)[EvoViewModel::class.java]
        val vocabulary = ViewModelProvider(compose.activity)[VocabularyViewModel::class.java]
        compose.runOnIdle { reading.open("p1-high-24") }; waitFor("pause")
        compose.runOnIdle { vocabulary.lookup() }; waitFor("dictionary-query")
        compose.onNodeWithTag("dictionary-query").performTextReplacement("apple"); waitFor("dictionary-headword")
        SystemClock.sleep(1200)
        val existingIds = fourteenTableFixture().vocabularyStudy.map { it.id }.toSet()
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        compose.waitUntil(10_000) { runBlocking { app.database.vocabularyStudyDao().records().any { it.id !in existingIds && it.durationMs > 0 } } }
        val before = runBlocking { app.backups.capture() }
        val record = before.vocabularyStudy.single { it.id !in existingIds }
        SystemClock.sleep(1200)
        assertEquals(before.vocabularyStudy, runBlocking { app.backups.capture().vocabularyStudy })
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED); waitFor("dictionary-headword")
        compose.activityRule.scenario.recreate(); waitFor("dictionary-headword")
        screenshot("lookup-keyboard")
        SystemClock.sleep(1000)
        compose.runOnIdle { vocabulary.discard() }
        compose.waitUntil(10_000) { runBlocking { app.database.vocabularyStudyDao().get(record.id)!!.durationMs > record.durationMs } }
        val after = runBlocking { app.backups.capture() }
        assertEquals(EvoJson.decodeFromString<Draft>(before.drafts.single { it.assetId == "p1-high-24" }.draftJson).durationMs,
            EvoJson.decodeFromString<Draft>(after.drafts.single { it.assetId == "p1-high-24" }.draftJson).durationMs)
        assertEquals(1, after.vocabularyStudy.count { it.id !in existingIds })
        compose.runOnIdle { reading.togglePause(); vocabulary.lookup() }; waitFor("dictionary-query")
        compose.onNodeWithTag("dictionary-query").performTextReplacement("apple"); waitFor("dictionary-headword")
        compose.runOnIdle { vocabulary.discard() }
        assertTrue(reading.state.value.session!!.draft.manuallyPaused)
    }

    @Test fun savedDetailEditingAndConfirmedDeletionRemoveOnlyAssociatedTiming() {
        compose.onNodeWithTag("nav-VOCABULARY").performClick(); compose.onNodeWithTag("vocabulary-saved-tab").performClick()
        val entry = runBlocking { app.database.vocabularyDao().backup().single() }
        compose.onNodeWithTag("vocabulary-entry-${entry.id}").performScrollTo().performClick(); waitFor("vocabulary-detail-word")
        SystemClock.sleep(1100)
        compose.onNodeWithTag("vocabulary-edit").performScrollTo().performClick(); waitFor("vocabulary-meaning")
        val model = ViewModelProvider(compose.activity)[VocabularyViewModel::class.java]
        runBlocking { withContextMain { model.prepareDataOperation() } }
        val before = runBlocking { app.database.vocabularyStudyDao().records() }
        SystemClock.sleep(1100); assertEquals(before, runBlocking { app.database.vocabularyStudyDao().records() })
        compose.runOnIdle { model.discard(); model.detail(entry.model()) }; waitFor("vocabulary-delete")
        compose.onNodeWithTag("vocabulary-delete").performScrollTo().performClick()
        compose.onNode(hasText("关联的详情浏览计时", substring = true)).assertExists()
        compose.onNodeWithTag("vocabulary-confirm-delete").performClick()
        compose.waitUntil(10_000) { runBlocking { app.database.vocabularyDao().backup().isEmpty() } }
        val rows = runBlocking { app.database.vocabularyStudyDao().records() }
        assertTrue(rows.none { it.kind == "saved" }); assertTrue(rows.any { it.kind == "lookup" })
    }
    private suspend fun <T> withContextMain(block: suspend () -> T): T = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Main) { block() }
}
