package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** The runner stops the real process between seed and verify. */
class ReadingSetProcessTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val expected get() = File(app.filesDir, "reading-set-process.json")
    @Test fun seed() = runBlocking {
        app.database.clearAllTables()
        seedBackupFixture(app.database, sixTableFixture())
        expected.writeText(EvoJson.encodeToString(app.backups.capture()))
    }
    @Test fun verify() = runBlocking {
        val snapshot = EvoJson.decodeFromString<BackupSnapshot>(expected.readText())
        assertEquals(snapshot, app.backups.capture())
        val row = snapshot.setDrafts.single()
        val draft = EvoJson.decodeFromString<SetDraft>(row.draftJson)
        assertEquals(draft, app.sets.openDraft(row.setId).draft)
        val history = snapshot.setAttempts.single()
        assertEquals(EvoJson.decodeFromString<SetAttempt>(history.attemptJson), app.sets.attempt(history.id))
        val attempt = app.sets.submit(draft)
        assertEquals(attempt, app.sets.submit(draft))
        app.sets.saveDraft(draft.copy(revision = draft.revision + 1))
        assertTrue(app.database.readingSetDao().backupDrafts().isEmpty())
        assertEquals(snapshot.drafts, app.backups.capture().drafts)
    }
}
