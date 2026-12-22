package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

@Serializable
private data class DeletionFixture(val removed: Set<String>, val kept: Attempt, val draft: Draft, val asset: ReadingAsset, val note: PassageAnnotation)

/** Invoked separately on a disposable emulator, with force-stop between stages. */
class HistoryProcessPersistenceTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val file get() = File(app.filesDir, "acceptance-history-deletion.json")
    private fun fixture() = EvoJson.decodeFromString<DeletionFixture>(file.readText())

    @Test fun seed() = runBlocking {
        app.database.clearAllTables()
        val removed = (1..2).map { app.repository.openDraft("p1-high-24").let { app.repository.submit(it.draft) } }
        val kept = app.repository.openDraft("p2-high-235").let { app.repository.submit(it.draft) }
        val session = app.repository.openDraft("p1-high-24")
        val draft = session.draft.copy(answers = mapOf("q1" to listOf("FALSE")), marked = setOf("q1"), revision = 2)
        app.repository.saveDraft(draft)
        val note = app.annotations.create(session.asset, AnnotationContent.anchor(session.asset, 0, 0, 4), "Preserved after deletion", "history-process-note")
        file.writeText(EvoJson.encodeToString(DeletionFixture(removed.map { it.id }.toSet(), kept, draft, session.asset, note)))
    }

    @Test fun delete() = runBlocking {
        val expected = fixture()
        assertEquals(2, app.repository.deleteAttempts(expected.removed))
        assertEquals(listOf(expected.kept.id), app.repository.history.first().map { it.id })
    }

    @Test fun verify() = runBlocking {
        val expected = fixture()
        assertEquals(listOf(expected.kept.id), app.repository.history.first().map { it.id })
        expected.removed.forEach { assertNull(app.database.readingDao().attempt(it)) }
        assertEquals(expected.kept, app.repository.attempt(expected.kept.id))
        val session = app.repository.openDraft(expected.asset.id)
        assertEquals(expected.draft, session.draft)
        assertEquals(expected.asset, session.asset)
        assertEquals(listOf(expected.note), app.annotations.annotations(expected.note.versionId).first())
        assertEquals(expected.asset, app.annotations.versionAsset(expected.note.versionId))
    }
}
