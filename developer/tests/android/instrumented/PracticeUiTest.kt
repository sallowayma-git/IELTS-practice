package org.ielts.evo.android

import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import java.io.File
import kotlinx.coroutines.flow.first

class PracticeUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    @get:Rule(order = 1) val failureEvidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) {
            runCatching { screenshot("failure-${description.methodName}", wait = false) }
            runCatching {
                val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
                File(folder, "failure-${description.methodName}.txt").writeText(compose.onRoot(useUnmergedTree = true).printToString())
            }
        }
    }
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()

    @Before fun prepare() {
        app.database.clearAllTables()
        compose.waitUntil(20_000) { compose.onAllNodesWithTag("library-list").fetchSemanticsNodes().isNotEmpty() }
    }

    private fun screenshot(name: String, wait: Boolean = true) {
        if (wait) compose.waitForIdle()
        val image = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        image.recycle()
    }

    private fun openPassage(query: String, id: String) {
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("library-search"))
        compose.onNodeWithTag("library-search").performScrollTo().performTextReplacement(query)
        compose.onNodeWithTag("library-search").performImeAction()
        compose.waitUntil(10_000) {
            androidx.core.view.ViewCompat.getRootWindowInsets(compose.activity.window.decorView)
                ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) != true
        }
        compose.onNodeWithTag("library-list").performScrollToNode(hasTestTag("open-$id"))
        compose.onNodeWithTag("open-$id").performScrollTo().assertIsDisplayed().performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("submit-practice").fetchSemanticsNodes().isNotEmpty() }
        if (compose.onAllNodesWithTag("pane-questions").fetchSemanticsNodes().isNotEmpty()) compose.onNodeWithTag("pane-questions").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("question-list").fetchSemanticsNodes().isNotEmpty() }
    }

    private fun openRubber() = openPassage("Rubber", "p1-high-24")

    @Test fun readingCanBeResumedReviewedAndFoundInHistory() {
        screenshot("phone-library")
        openRubber()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("option-q1-FALSE"))
        compose.onNodeWithTag("option-q1-FALSE").performClick()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("mark-q1"))
        compose.onNodeWithTag("mark-q1").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithText("已保存").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("question-jumps").performScrollToNode(hasTestTag("jump-q13"))
        compose.onNodeWithTag("jump-q13").performClick()
        compose.waitUntil(10_000) { kotlinx.coroutines.runBlocking { app.repository.openDraft("p1-high-24").draft.currentQuestionId == "q13" } }
        compose.waitForIdle()
        compose.onNodeWithTag("answer-q13").assertIsDisplayed()
        compose.waitUntil(10_000) { kotlinx.coroutines.runBlocking { app.repository.openDraft("p1-high-24").draft.questionIndex > 8 } }
        compose.activityRule.scenario.recreate()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("question-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("answer-q13").assertIsDisplayed()
        compose.onNodeWithTag("leave-practice").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("library-list").fetchSemanticsNodes().isNotEmpty() }
        openRubber()
        compose.activityRule.scenario.recreate()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("question-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("option-q1-FALSE"))
        compose.activityRule.scenario.onActivity { it.requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE }
        compose.waitUntil(10_000) { compose.activity.resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE }
        compose.activityRule.scenario.onActivity { it.requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT }
        compose.waitUntil(10_000) { compose.activity.resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_PORTRAIT }
        reveal("option-q1-FALSE")
        compose.onNodeWithTag("option-q1-FALSE").assertIsSelected()
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag("mark-q1"))
        compose.onNodeWithTag("mark-q1").assertTextContains("已标记")
        screenshot("phone-practice")
        compose.onNodeWithTag("submit-practice").performClick()
        compose.onNodeWithText("还有 12 道题未作答。提交后可查看答案与解析，本次练习将保存到历史记录。").assertExists()
        compose.onNodeWithTag("confirm-submit").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("review-score").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("review-score").assertTextEquals("1 / 13")
        screenshot("phone-review")
        compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("history-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("records-history-tab").assertIsSelected()
        val historyId = kotlinx.coroutines.runBlocking { app.repository.history.first().single().id }
        compose.onNodeWithTag("history-$historyId").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("review-score").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("review-history").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("history-list").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("records-history-tab").assertIsSelected()
        compose.onNodeWithText("1 / 13 题正确").assertExists()
        screenshot("phone-history")
        compose.onNodeWithTag("history-$historyId").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("review-score").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("review-score").assertTextEquals("1 / 13")
    }

    @Test fun darkThemeKeepsLibraryReadable() {
        compose.onNodeWithTag("nav-SETTINGS").performClick()
        compose.onNodeWithTag("settings-list").performScrollToNode(hasTestTag("theme-dark"))
        compose.onNodeWithTag("theme-dark").performScrollTo().assertIsDisplayed().performClick()
        compose.waitUntil(10_000) {
            compose.onAllNodes(hasTestTag("theme-dark") and isSelected()).fetchSemanticsNodes().isNotEmpty()
        }
        compose.waitUntil(10_000) {
            !androidx.core.view.WindowCompat.getInsetsController(compose.activity.window, compose.activity.window.decorView).isAppearanceLightStatusBars
        }
        compose.onNodeWithTag("nav-LIBRARY").performClick()
        compose.onNodeWithText("今天，读懂一篇。").assertExists()
        screenshot("phone-dark")
        compose.onNodeWithTag("nav-SETTINGS").performClick()
        compose.onNodeWithTag("settings-list").performScrollToNode(hasTestTag("theme-light"))
        compose.onNodeWithTag("theme-light").performScrollTo().assertIsDisplayed().performClick()
    }

    @Test fun wideWindowShowsPassageAndQuestionsTogether() {
        val wide = app.resources.configuration.screenWidthDp >= 840
        if (InstrumentationRegistry.getArguments().getString("requireWide") == "true") org.junit.Assert.assertTrue("Wide window required", wide)
        else org.junit.Assume.assumeTrue(wide)
        openRubber()
        compose.onNodeWithTag("dual-pane").assertExists()
        compose.onNodeWithTag("passage-list").assertIsDisplayed()
        compose.onNodeWithTag("question-list").assertIsDisplayed()
        screenshot("tablet-practice")
        leaveToLibrary()
        checkTableCards("tablet-table")
    }
    private fun reveal(tag: String) {
        compose.onNodeWithTag("question-list").performScrollToNode(hasTestTag(tag))
        compose.onNodeWithTag(tag).performScrollTo()
    }

    @Test fun allApprovedPassagesCanBeAnsweredAndSubmittedWithNativeControls() {
        val assets = kotlinx.coroutines.runBlocking { app.repository.assets() }
        org.junit.Assert.assertEquals(12, assets.size)
        org.junit.Assert.assertEquals(160, assets.sumOf { it.questions.size })
        for (asset in assets) {
            openPassage(asset.title, asset.id)
            for (group in asset.groups) {
                if (group.sharedSelection) {
                    for (answer in group.questions.flatMap { it.correctAnswers }.distinct()) {
                        val tag = "shared-${group.id}-$answer"
                        reveal(tag)
                        compose.onNodeWithTag(tag).performClick()
                    }
                } else for (question in group.questions) {
                    val answer = question.correctAnswers.first()
                    if (question.control == "text") {
                        reveal("answer-${question.id}")
                        compose.onNodeWithTag("answer-${question.id}").performTextReplacement(answer)
                        compose.onNodeWithTag("answer-${question.id}").performImeAction()
                        compose.waitUntil(10_000) {
                            androidx.core.view.ViewCompat.getRootWindowInsets(compose.activity.window.decorView)
                                ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) != true
                        }
                    } else if (question.options.size > 4) {
                        reveal("answer-${question.id}")
                        compose.onNodeWithTag("answer-${question.id}").performClick()
                        compose.onNodeWithTag("choice-list").performScrollToNode(hasTestTag("option-${question.id}-$answer"))
                        compose.onNodeWithTag("option-${question.id}-$answer").performClick()
                    } else {
                        reveal("option-${question.id}-$answer")
                        compose.onNodeWithTag("option-${question.id}-$answer").performClick()
                    }
                }
            }
            compose.onNodeWithTag("submit-practice").performClick()
            compose.onNodeWithTag("confirm-submit").performClick()
            compose.waitUntil(10_000) { compose.onAllNodesWithTag("review-score").fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithTag("review-score").assertTextEquals("${asset.questions.size} / ${asset.questions.size}")
            compose.onNodeWithTag("review-history").performClick()
            compose.onNodeWithTag("nav-LIBRARY").performClick()
        }
    }

    private fun leaveToLibrary() {
        compose.onNodeWithTag("leave-practice").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("library-list").fetchSemanticsNodes().isNotEmpty() }
    }

    private fun choose(question: String, answer: String) {
        reveal("answer-$question")
        compose.onNodeWithTag("answer-$question").performClick()
        compose.onNodeWithTag("choice-list").performScrollToNode(hasTestTag("option-$question-$answer"))
        compose.onNodeWithTag("option-$question-$answer").assertIsEnabled().performClick()
    }

    @Test fun libraryTotalsRemainStableWhenFilteringAndSearching() {
        compose.waitUntil(10_000) { kotlinx.coroutines.runBlocking { app.repository.assets().size == 12 } }
        compose.onNodeWithTag("library-passage-count").assertTextEquals("12 篇精选")
        compose.onNodeWithTag("library-question-count").assertTextEquals("160 道题")
        compose.onNodeWithTag("filter-P2").performClick()
        compose.onNodeWithTag("library-search").performTextReplacement("Biomimicry")
        compose.onNodeWithTag("library-search").performImeAction()
        compose.onNodeWithTag("library-list").performScrollToIndex(0)
        compose.onNodeWithTag("library-passage-count").assertTextEquals("12 篇精选")
        compose.onNodeWithTag("library-question-count").assertTextEquals("160 道题")
    }

    @Test fun expandedControlsRespectReuseHeadingsAndThreeChoiceLimit() {
        openPassage("Biomimicry", "p2-low-06")
        choose("q3", "C")
        choose("q5", "C")
        compose.onNodeWithTag("answer-q5").assertTextContains("C", substring = true)
        leaveToLibrary()
        openPassage("Should space", "p2-high-14")
        choose("q1", "vi")
        reveal("answer-q2")
        compose.onNodeWithText("Choose the heading for Paragraph B.").assertExists()
        compose.onNodeWithTag("answer-q2").performClick()
        compose.onNodeWithTag("choice-list").performScrollToNode(hasTestTag("option-q2-vi"))
        compose.onNodeWithTag("option-q2-vi").assertIsNotEnabled()
        compose.onNodeWithTag("choice-list").performScrollToNode(hasTestTag("option-q2-iii"))
        compose.onNodeWithTag("option-q2-iii").performClick()
        leaveToLibrary()
        openPassage("Whale Culture", "p3-high-15")
        for (letter in listOf("D", "A", "C")) {
            reveal("shared-group-3-$letter")
            compose.onNodeWithTag("shared-group-3-$letter").performClick()
        }
        reveal("shared-group-3-F")
        compose.onNodeWithTag("shared-group-3-F").assertIsNotEnabled()
        reveal("shared-group-3-C")
        compose.onNodeWithTag("shared-group-3-C").performClick()
        reveal("shared-group-3-F")
        compose.onNodeWithTag("shared-group-3-F").assertIsEnabled()
        reveal("shared-group-3-C")
        compose.onNodeWithTag("shared-group-3-C").performClick()
        compose.onNodeWithTag("submit-practice").performClick()
        compose.onNodeWithTag("confirm-submit").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("review-score").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("review-score").assertTextEquals("3 / 14")
    }

    private fun checkTableCards(evidence: String) {
        openPassage("Development of Plastics", "p1-medium-20")
        val first = hasText("Name: Celluloid", substring = true)
        compose.onNodeWithTag("question-list").performScrollToNode(first)
        compose.onNode(first).performScrollTo().assertIsDisplayed()
        for (label in listOf("Date: 1860s", "Country of origin: USA", "Properties:", "Common uses:", "〔1〕")) {
            compose.onNode(first).assertTextContains(label, substring = true)
        }
        screenshot(evidence)
        val last = hasText("Name: Polyurethane", substring = true)
        compose.onNodeWithTag("question-list").performScrollToNode(last)
        compose.onNode(last).performScrollTo().assertIsDisplayed().assertTextContains("Name: Polyurethane\nDate:\nCountry of origin: Germany", substring = true)
        compose.onNode(last).assertTextContains("〔7〕", substring = true)
        reveal("answer-q7")
        compose.onNodeWithTag("answer-q7").performTextReplacement("foam")
        compose.onNodeWithTag("answer-q7").performImeAction()
        compose.onNodeWithTag("submit-practice").assertIsDisplayed()
    }

    @Test fun tableRowsKeepColumnLabelsEmptyCellsAndAnswerGaps() = checkTableCards("phone-table")

    @Test fun textEntryStaysVisibleAboveTheKeyboard() {
        openPassage("ferret", "p2-high-235")
        reveal("answer-q1")
        compose.onNodeWithTag("answer-q1").performClick().performTextInput("Siberian polecat")
        compose.waitUntil(10_000) {
            androidx.core.view.ViewCompat.getRootWindowInsets(compose.activity.window.decorView)
                ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) == true
        }
        compose.onNodeWithTag("answer-q1").assertIsDisplayed()
        compose.onNodeWithTag("submit-practice").assertIsDisplayed()
        screenshot("phone-keyboard")
        reveal("answer-q4")
        compose.onNodeWithTag("answer-q4").performClick()
        compose.onNodeWithTag("choice-list").performScrollToNode(hasTestTag("option-q4-A"))
        compose.onNodeWithTag("option-q4-A").performClick()
        compose.waitUntil(10_000) {
            androidx.core.view.ViewCompat.getRootWindowInsets(compose.activity.window.decorView)
                ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) != true
        }
        compose.onNodeWithTag("answer-q4").assertTextContains("A", substring = true)
    }

    @Test fun largeFontKeepsPracticeActionsReachable() {
        screenshot("phone-large-font-library")
        openRubber()
        compose.onNodeWithTag("submit-practice").assertIsDisplayed()
        reveal("mark-q1")
        compose.onNodeWithTag("mark-q1").assertIsDisplayed()
        screenshot("phone-large-font-practice")
        leaveToLibrary()
        checkTableCards("phone-large-font-table")
    }

}
