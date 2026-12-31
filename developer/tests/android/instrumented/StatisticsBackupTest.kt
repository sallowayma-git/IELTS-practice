package org.ielts.evo.android

import androidx.room.Room
import androidx.room.testing.MigrationTestHelper
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class StatisticsBackupTest {
    @get:Rule val migration = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), EvoDatabase::class.java)
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()

    @Test fun fourteenCategoriesSurviveExportReplacementAndDatabaseReopen() = runBlocking {
        val name = "statistics-roundtrip.db"; app.deleteDatabase(name)
        var db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        val file = File(app.filesDir, "statistics-roundtrip.zip")
        try {
            seedBackupFixture(db, fourteenTableFixture())
            val source = RoomBackupRepository(db).capture()
            BackupArchive.write(file, source, "2026-12-31T01:00:00Z", BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)
            val importer = FileBackupImporter(File(app.cacheDir, "statistics-roundtrip"), BackupSource { file.inputStream() }, BuildConfig.APPLICATION_ID)
            val prepared = importer.prepare("backup")
            assertEquals(source, prepared.snapshot); assertEquals(2, prepared.manifest.counts.vocabularyStudy)
            val restore = RoomBackupRestoreRepository(db)
            restore.replace(BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()), source.fingerprint())
            assertEquals(BackupCounts(0, 0, 0, 0), restore.current().counts)
            importer.verify(prepared); restore.replace(prepared.snapshot, restore.current().fingerprint)
            assertEquals(source, RoomBackupRepository(db).capture()); importer.discard(prepared)
            db.close(); db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
            assertEquals(source, RoomBackupRepository(db).capture())
        } finally { db.close(); app.deleteDatabase(name); file.delete() }
    }
    @Test fun viewingInsertFailureRollsBackAllFourteenCategories() = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try {
            seedBackupFixture(db, thirteenTableFixture())
            val before = RoomBackupRepository(db).capture()
            db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_timing_restore BEFORE INSERT ON vocabulary_study BEGIN SELECT RAISE(ABORT, 'injected'); END")
            val restore = RoomBackupRestoreRepository(db)
            assertTrue(runCatching { restore.replace(fourteenTableFixture(), before.fingerprint()) }.isFailure)
            assertEquals(before, RoomBackupRepository(db).capture()); assertEquals(0L, db.operations.generation.value)
            db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_timing_restore")
            restore.replace(fourteenTableFixture(), before.fingerprint())
            assertEquals(fourteenTableFixture(), RoomBackupRepository(db).capture())
        } finally { db.close() }
    }
    @Test fun schemaSixMigrationPreservesAllThirteenCategoriesWithoutInventingTiming() = runBlocking {
        val name = "statistics-migration.db"; app.deleteDatabase(name)
        var db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try {
            seedBackupFixture(db, thirteenTableFixture())
            val before = RoomBackupRepository(db).capture()
            db.openHelper.writableDatabase.execSQL("DROP TABLE vocabulary_study")
            val oldSchema = InstrumentationRegistry.getInstrumentation().context.assets
                .open("org.ielts.evo.android.data.EvoDatabase/6.json").bufferedReader().use { it.readText() }
            val hash = org.json.JSONObject(oldSchema).getJSONObject("database").getString("identityHash")
            db.openHelper.writableDatabase.execSQL("UPDATE room_master_table SET identity_hash = ?", arrayOf(hash))
            db.openHelper.writableDatabase.version = 6; db.close()
            migration.runMigrationsAndValidate(name, 7, true, EvoDatabase.MIGRATION_6_7).close()
            db = Room.databaseBuilder(app, EvoDatabase::class.java, name).addMigrations(EvoDatabase.MIGRATION_6_7).build()
            assertEquals(before, RoomBackupRepository(db).capture()); assertTrue(db.vocabularyStudyDao().records().isEmpty())
        } finally { db.close(); app.deleteDatabase(name) }
    }
}
