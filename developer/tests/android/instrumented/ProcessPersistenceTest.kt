package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import java.io.File
import org.junit.Assert.*
import org.junit.Test

/** Run seed and verify in separate adb instrumentation invocations, with force-stop
 * and adb install -r between them. See run_device_checks.py. */
class ProcessPersistenceTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()

    private val expectedAttempt get() = File(app.filesDir, "acceptance-attempt.json")

    @Test fun seed() = runBlocking {
        val previous = app.repository.openDraft("p1-high-24")
        val attempt = app.repository.submit(previous.draft.copy(answers = mapOf("q1" to listOf("FALSE")), durationMs = 42000, revision = previous.draft.revision + 1))
        expectedAttempt.writeText(EvoJson.encodeToString(attempt))
        val session = app.repository.openDraft("p2-high-235")
        app.repository.saveDraft(session.draft.copy(answers = mapOf("q1" to listOf("Siberian polecat")),
            marked = setOf("q1"), pane = "questions", currentQuestionId = "q1",
            passageIndex = 2, passageOffset = 30, durationMs = 12500, revision = session.draft.revision + 1))
    }

    @Test fun verify() = runBlocking {
        val draft = app.repository.openDraft("p2-high-235").draft
        assertEquals(listOf("Siberian polecat"), draft.answers["q1"])
        assertEquals(setOf("q1"), draft.marked)
        assertEquals("questions", draft.pane)
        assertEquals(2, draft.passageIndex)
        assertEquals(30, draft.passageOffset)
        assertEquals(12500L, draft.durationMs)
        val expected = EvoJson.decodeFromString<Attempt>(expectedAttempt.readText())
        assertEquals(expected, app.repository.attempt(expected.id))
        assertTrue(app.repository.history.first().any { it.id == expected.id })
        app.repository.assets()
        assertEquals(draft, app.repository.openDraft("p2-high-235").draft)
        assertEquals(expected, app.repository.attempt(expected.id))
    }
}
