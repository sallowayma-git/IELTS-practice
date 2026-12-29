package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** The host stops the real process between seed and verify, retaining all eleven tables. */
class VocabularyProcessTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    @Test fun seed() = runBlocking {
        app.database.clearAllTables(); seedBackupFixture(app.database, elevenTableFixture())
        File(app.filesDir, "vocabulary-process.json").writeText(EvoJson.encodeToString(app.backups.capture()))
    }
    @Test fun verify() = runBlocking {
        val original = EvoJson.decodeFromString<BackupSnapshot>(File(app.filesDir, "vocabulary-process.json").readText())
        assertEquals(original, app.backups.capture())
        val row = original.vocabulary.single()
        assertEquals(EvoJson.decodeFromString<VocabularyEntry>(row.entryJson), app.vocabulary.get(row.id))
        assertTrue(app.vocabulary.get(row.id).contexts.single().text.isNotEmpty())
        val edited = app.vocabulary.update(app.vocabulary.get(row.id), "changed-custom", "new meaning", "retained after restart", app.database.operations.generation.value)
        assertEquals(row.revision + 1, edited.revision)
        assertEquals(original.copy(vocabulary = emptyList()), app.backups.capture().copy(vocabulary = emptyList()))
    }
}
