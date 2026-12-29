package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class VocabularyBackupTest {
    @Test fun elevenCategoryArchiveReplacesAndRestoresEveryOriginalColumn() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        app.database.clearAllTables(); seedBackupFixture(app.database, elevenTableFixture())
        val before = app.backups.capture()
        val file = File(app.filesDir, "vocabulary-roundtrip.zip")
        BackupArchive.write(file, before, "2026-12-29T01:00:00Z", BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)
        val importer = FileBackupImporter(File(app.cacheDir, "vocabulary-roundtrip"), BackupSource { file.inputStream() }, BuildConfig.APPLICATION_ID)
        importer.initialize(); val prepared = importer.prepare("roundtrip")
        try {
            assertEquals(before, prepared.snapshot); assertEquals(1, prepared.manifest.counts.vocabulary)
            app.restoreRepository.replace(BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()), before.fingerprint())
            assertTrue(app.database.vocabularyDao().backup().isEmpty())
            importer.verify(prepared)
            app.restoreRepository.replace(prepared.snapshot, app.restoreRepository.current().fingerprint)
            assertEquals(before, app.backups.capture())
        } finally { importer.discard(prepared) }
    }
}
