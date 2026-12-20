package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.data.RoomReadingRepository
import java.io.File
import org.junit.Assert.*
import org.junit.Test

/** Run seed and verify in separate adb instrumentation invocations, with force-stop
 * and adb install -r between them. See run_device_checks.py. */
class ProcessPersistenceTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()

    private val expectedAttempt get() = File(app.filesDir, "acceptance-attempt.json")
    private val expectedDraft get() = File(app.filesDir, "acceptance-draft.json")
    private val expectedAsset get() = File(app.filesDir, "acceptance-draft-asset.json")
    private val expectedAnnotations get() = File(app.filesDir, "acceptance-annotations.json")

    @Test fun seed() = runBlocking {
        val oldRepo = RoomReadingRepository(app.database) { phaseOnePack() }
        val previous = oldRepo.openDraft("p1-high-24")
        val attempt = oldRepo.submit(previous.draft.copy(answers = mapOf("q1" to listOf("FALSE")), durationMs = 42000, revision = previous.draft.revision + 1))
        expectedAttempt.writeText(EvoJson.encodeToString(attempt))
        val session = oldRepo.openDraft("p2-high-235")
        val saved = session.draft.copy(answers = mapOf("q1" to listOf("Siberian polecat")),
            marked = setOf("q1"), pane = "questions", currentQuestionId = "q1",
            passageIndex = 2, passageOffset = 30, questionIndex = 1, questionOffset = 8,
            durationMs = 12500, revision = session.draft.revision + 1)
        oldRepo.saveDraft(saved)
        expectedDraft.writeText(EvoJson.encodeToString(saved))
        expectedAsset.writeText(EvoJson.encodeToString(session.asset))
        val oldAnnotation = app.annotations.create(previous.asset, AnnotationContent.anchor(previous.asset, 0, 0, 4), "persisted history note", "process-history")
        val draftAnnotation = app.annotations.create(session.asset, AnnotationContent.anchor(session.asset, 0, 0, 4), "persisted draft note", "process-draft")
        expectedAnnotations.writeText(EvoJson.encodeToString(listOf(oldAnnotation, draftAnnotation)))
    }

    @Test fun verify() = runBlocking {
        val draft = app.repository.openDraft("p2-high-235").draft
        assertEquals(EvoJson.decodeFromString<Draft>(expectedDraft.readText()), draft)
        assertEquals(EvoJson.decodeFromString<ReadingAsset>(expectedAsset.readText()), app.repository.openDraft("p2-high-235").asset)
        assertEquals(listOf("Siberian polecat"), draft.answers["q1"])
        assertEquals(setOf("q1"), draft.marked)
        assertEquals("questions", draft.pane)
        assertEquals(2, draft.passageIndex)
        assertEquals(30, draft.passageOffset)
        assertEquals(12500L, draft.durationMs)
        val expected = EvoJson.decodeFromString<Attempt>(expectedAttempt.readText())
        val annotations = EvoJson.decodeFromString<List<PassageAnnotation>>(expectedAnnotations.readText())
        for (annotation in annotations) {
            assertTrue(app.annotations.annotations(annotation.versionId).first().contains(annotation))
            AnnotationContent.validate(app.annotations.versionAsset(annotation.versionId), annotation.anchor)
        }
        assertEquals(expected, app.repository.attempt(expected.id))
        assertTrue(app.repository.history.first().any { it.id == expected.id })
        assertEquals(12, app.repository.assets().size)
        assertEquals(160, app.repository.assets().sumOf { it.questions.size })
        assertEquals(draft, app.repository.openDraft("p2-high-235").draft)
        assertEquals(expected, app.repository.attempt(expected.id))
        val oldPack = phaseOnePack()
        val changed = changedRubber(oldPack.assets.single { it.id == "p1-high-24" })
        val updated = RoomReadingRepository(app.database) { oldPack.copy(assets = app.repository.assets().map { if (it.id == changed.id) changed else it }) }
        assertEquals(expected, updated.attempt(expected.id))
        val next = updated.openDraft(changed.id)
        assertTrue(app.annotations.annotations(AnnotationContent.versionId(changed)).first().isEmpty())
        assertTrue(app.annotations.annotations(annotations.first().versionId).first().contains(annotations.first()))
        assertEquals(changed, next.asset)
        assertEquals(0.0, updated.submit(next.draft.copy(answers = mapOf("q1" to listOf("FALSE")), revision = 1)).score.correct, 0.0)
        assertEquals(expected, updated.attempt(expected.id))
    }
}
