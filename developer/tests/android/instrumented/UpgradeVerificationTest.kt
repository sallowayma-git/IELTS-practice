package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** Only reads records seeded by the original distributed APK. No reset or seed. */
class UpgradeVerificationTest {
    @Test fun persistedRecordsRemainReadable() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val baseline = InstrumentationRegistry.getArguments().getString("upgradeBaseline")
        require(baseline in setOf("p1", "p2-04", "p2-05", "p2-beta2", "p3-beta3", "p3-beta4", "p3-beta5", "p3-stable"))
        assertEquals(3, app.database.openHelper.readableDatabase.version)
        val session = app.repository.openDraft("p2-high-235")
        assertEquals(listOf("Siberian polecat"), session.draft.answers["q1"])
        assertEquals(setOf("q1"), session.draft.marked)
        assertEquals("questions", session.draft.pane)
        assertEquals("q1", session.draft.currentQuestionId)
        assertEquals(2, session.draft.passageIndex)
        assertEquals(30, session.draft.passageOffset)
        assertEquals(12500L, session.draft.durationMs)
        val expected = EvoJson.decodeFromString<Attempt>(File(app.filesDir, "acceptance-attempt.json").readText())
        assertEquals(expected, app.repository.attempt(expected.id))
        val backup = app.backups.capture()
        backup.validate()
        val prepared = app.backupExporter.prepare(backup)
        try {
            assertEquals(backup.counts(), BackupArchive.verify(prepared.file).counts)
            assertEquals(backup, app.backups.capture())
        } finally { app.backupExporter.discard(prepared) }
        assertEquals(listOf(expected.id), app.repository.history.first().map { it.id })
        val assets = listOf(session.asset, expected.asset)
        for (asset in assets) {
            val notes = app.annotations.annotations(AnnotationContent.versionId(asset)).first()
            if (baseline == "p1") assertTrue(notes.isEmpty()) else {
                assertEquals(1, notes.size)
                val note = notes.single()
                AnnotationContent.validate(app.annotations.versionAsset(note.versionId), note.anchor)
                assertEquals(if (asset.id == session.asset.id) "persisted draft note" else "persisted history note", note.note)
            }
        }
        assertEquals(12, app.repository.assets().size)
        assertEquals(160, app.repository.assets().sumOf { it.questions.size })
        assertEquals(session, app.repository.openDraft("p2-high-235"))
        assertEquals(expected, app.repository.attempt(expected.id))
    }
}
