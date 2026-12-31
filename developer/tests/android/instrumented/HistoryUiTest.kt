package org.ielts.evo.android

import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.data.RoomReadingRepository
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class HistoryUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    @get:Rule(order = 1) val failures = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) {
            runCatching { screenshot("failure-${description.methodName}") }
        }
    }
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())

    @Before fun prepare() {
        app.database.clearAllTables()
        runBlocking { app.preferences.setTheme("system") }
        waitFor("library-list")
    }

    private fun waitFor(tag: String) = compose.waitUntil(20_000) { compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }
    private fun click(tag: String) = compose.onNodeWithTag(tag).assertIsDisplayed().performClick()
    private fun historyAction(tag: String) {
        compose.onNodeWithTag("history-list").performScrollToNode(hasTestTag(tag))
        click(tag)
    }
    private fun history() { click("nav-HISTORY"); click("records-history-tab"); waitFor("history-list") }
    private fun count(expected: Int) = compose.waitUntil(10_000) { runBlocking { app.repository.history.first().size == expected } }
    private fun seed(count: Int = 3): List<Attempt> = runBlocking {
        (1..count).map { app.repository.openDraft("p1-high-24").let { app.repository.submit(it.draft) } }
    }
    private fun screenshot(name: String) {
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "history-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }

    @Test fun singleDeletionCancellationFailureRetryAndCounts() {
        val attempts = seed()
        history()
        val id = attempts.first().id
        historyAction("history-delete-$id")
        compose.onNodeWithText("删除这条练习记录？").assertExists()
        click("history-cancel-delete")
        count(3)
        app.database.openHelper.writableDatabase.execSQL("CREATE TRIGGER fail_history_delete BEFORE DELETE ON attempts BEGIN SELECT RAISE(ABORT, 'simulated failure'); END")
        try {
            historyAction("history-delete-$id"); click("history-confirm-delete")
            waitFor("history-delete-error")
            count(3)
            screenshot("failed-delete")
        } finally { app.database.openHelper.writableDatabase.execSQL("DROP TRIGGER fail_history_delete") }
        click("history-confirm-delete")
        count(2); waitFor("history-manage")
        compose.onNodeWithTag("history-$id").assertDoesNotExist()
        historyAction("history-${attempts.last().id}")
        waitFor("review-score"); click("review-history")
        click("nav-LIBRARY"); waitFor("library-list")
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-attempt-count"))
        compose.onNodeWithTag("library-attempt-count").assertTextEquals("2 次")
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-status-p1-high-24"))
        compose.onNodeWithTag("library-status-p1-high-24").assertTextEquals("已完成 2 次")
    }

    @Test fun batchSelectionAndConfirmationSurviveRecreationAndRotation() {
        val attempts = seed()
        history(); historyAction("history-manage")
        compose.onNodeWithTag("history-delete-selected").assertIsNotEnabled()
        historyAction("history-select-${attempts[0].id}")
        historyAction("history-select-${attempts[1].id}")
        compose.activityRule.scenario.recreate()
        historyAction("history-delete-selected")
        compose.onNodeWithText("删除 2 条练习记录？").assertExists()
        compose.activityRule.scenario.recreate()
        compose.onNodeWithText("删除 2 条练习记录？").assertExists()
        val previous = compose.activity
        val target = if (previous.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE)
            ActivityInfo.SCREEN_ORIENTATION_PORTRAIT else ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
        val expected = if (target == ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT
        compose.runOnUiThread { previous.requestedOrientation = target }
        var stableSince = 0L
        compose.waitUntil(15_000) {
            val stable = compose.runOnUiThread {
                androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED).filterIsInstance<MainActivity>()
                    .any { it !== previous && it.resources.configuration.orientation == expected && it.window.decorView.let { view ->
                        view.isAttachedToWindow && !view.isLayoutRequested && if (expected == Configuration.ORIENTATION_LANDSCAPE) view.width > view.height else view.height > view.width
                    } }
            }
            if (!stable) { stableSince = 0; false } else {
                if (stableSince == 0L) stableSince = android.os.SystemClock.uptimeMillis()
                android.os.SystemClock.uptimeMillis() - stableSince >= 500
            }
        }
        compose.onNodeWithText("删除 2 条练习记录？").assertExists()
        screenshot("rotated-confirmation")
        device.pressBack(); waitFor("history-delete-selected")
        compose.onNodeWithTag("history-selection-count").assertTextEquals("已选择 2 条")
        historyAction("history-delete-selected"); click("history-confirm-delete")
        count(1); waitFor("history-manage")
        assertEquals(attempts[2], runBlocking { app.repository.attempt(attempts[2].id) })
        historyAction("history-manage"); device.pressBack(); waitFor("history-manage")
        device.pressBack(); waitFor("library-list")
    }

    @Test fun deletingLastOldVersionAttemptKeepsDraftAndArchivedNotesAccessible() {
        val original = runBlocking {
            val old = RoomReadingRepository(app.database) { phaseOnePack() }
            val session = old.openDraft("p1-high-24")
            // Deliberately distinct passage text creates an archived content version.
            val asset = session.asset.copy(passage = listOf(ContentBlock(text = "Archived text for a preserved annotation.")))
            old.submit(session.draft)
            val archive = RoomReadingRepository(app.database) { phaseOnePack().copy(assets = listOf(asset)) }
            val archived = archive.openDraft(asset.id)
            val attempt = archive.submit(archived.draft)
            app.annotations.create(asset, AnnotationContent.anchor(asset, 0, 0, 8), "Retained archived note", "history-archived-note")
            val active = app.repository.openDraft(asset.id)
            app.repository.saveDraft(active.draft.copy(answers = mapOf("q1" to listOf("FALSE")), revision = 1))
            attempt
        }
        val draftBefore = runBlocking { app.database.readingDao().draft(original.asset.id) }
        history(); historyAction("history-delete-${original.id}"); click("history-confirm-delete")
        count(1); waitFor("history-manage")
        assertEquals(draftBefore, runBlocking { app.database.readingDao().draft(original.asset.id) })
        click("nav-LIBRARY")
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-${original.asset.id}"))
        click("open-${original.asset.id}"); waitFor("submit-practice")
        if (compose.onAllNodesWithTag("pane-passage").fetchSemanticsNodes().isNotEmpty()) click("pane-passage")
        waitFor("annotations-open"); click("annotations-open"); waitFor("annotations-list")
        compose.onNodeWithTag("annotations-list").performScrollToNode(hasTestTag("annotation-versions"))
        click("annotation-versions")
        val version = AnnotationContent.versionId(original.asset)
        compose.onNodeWithTag("annotations-list").performScrollToNode(hasTestTag("annotation-version-$version"))
        click("annotation-version-$version")
        // The archived snapshot opens first; its annotations remain available in the list.
        compose.onNodeWithTag("archived-annotations-open").performClick()
        compose.onNodeWithText("Retained archived note").assertExists()
        screenshot("retained-archived-note")
    }

    @Test fun historyControlsRemainUsable() {
        seed(12)
        runBlocking { app.preferences.setTheme("dark") }
        history(); historyAction("history-manage"); click("history-select-all")
        compose.onNodeWithTag("history-selection-count").assertTextEquals("已选择 12 条")
        click("history-select-all")
        compose.onNodeWithTag("history-delete-selected").assertIsNotEnabled()
        click("history-select-all"); click("history-delete-selected")
        compose.onNodeWithText("删除 12 条练习记录？").assertExists()
        compose.onNodeWithTag("history-cancel-delete").assertIsDisplayed()
        compose.onNodeWithTag("history-confirm-delete").assertIsDisplayed()
        screenshot("dark-confirmation")
        click("history-cancel-delete"); count(12)
        historyAction("history-delete-selected"); click("history-confirm-delete")
        count(0); waitFor("history-empty")
        compose.onNodeWithTag("history-manage").assertDoesNotExist()
        compose.activityRule.scenario.recreate(); waitFor("history-empty")
        screenshot("empty")
    }
}
