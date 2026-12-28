package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** The device runner force-stops the actual app process between these methods. */
class MistakeProcessTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val expected get() = File(app.filesDir, "mistake-process.json")
    @Test fun seed() = runBlocking {
        app.database.clearAllTables()
        seedBackupFixture(app.database, tenTableFixture())
        expected.writeText(EvoJson.encodeToString(app.backups.capture()))
    }
    @Test fun verify() = runBlocking {
        val snapshot = EvoJson.decodeFromString<BackupSnapshot>(expected.readText())
        assertEquals(snapshot, app.backups.capture())
        val saved = EvoJson.decodeFromString<MistakeReviewDraft>(snapshot.reviewDrafts.single().draftJson)
        val detail = app.mistakes.openDraft(saved.mistakeId)
        assertFalse(detail.sourceAvailable); assertEquals(saved, detail.draft)
        assertEquals(1, detail.attempts.size)
        val result = app.mistakes.submit(saved)
        assertEquals(2L, result.sequence); assertEquals(result, app.mistakes.submit(saved))
        app.mistakes.saveDraft(saved.copy(practice = saved.practice.copy(revision = 999)))
        assertTrue(app.database.mistakeReviewDao().drafts().isEmpty())
        assertEquals(snapshot.attempts, app.backups.capture().attempts)
        assertEquals(snapshot.setAttempts, app.backups.capture().setAttempts)
        assertEquals(snapshot.annotations, app.backups.capture().annotations)
        app.mistakes.delete(saved.mistakeId)
        assertNull(app.database.mistakeReviewDao().entry(saved.mistakeId))
        assertTrue(app.database.mistakeReviewDao().attempts().isEmpty())
    }
}
