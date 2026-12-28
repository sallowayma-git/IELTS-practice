package org.ielts.evo.android

import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class ReadingSetRepositoryTest {
    private val app = ApplicationProvider.getApplicationContext<EvoApplication>()
    private fun sets(db: EvoDatabase) = RoomReadingSetRepository.create(app, db, RoomReadingRepository.create(app, db))
    private fun exercise(test: suspend CoroutineScope.(EvoDatabase, RoomReadingSetRepository) -> Unit) = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try { test(db, sets(db)) } finally { db.close() }
    }

    @Test fun threePassageStateSurvivesReopenIndependentlyOfSingleDraft() = runBlocking {
        val name = "reading-sets-reopen.db"
        app.deleteDatabase(name)
        var db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try {
            val single = RoomReadingRepository.create(app, db).openDraft("p1-high-01")
            val session = sets(db).openDraft("practice-set-01")
            val draft = session.draft.copy(activeAssetId = session.snapshot.assets[2].id, durationMs = 8200,
                manuallyPaused = true, revision = 8, passages = session.draft.passages.mapValues { (id, p) ->
                    p.copy(answers = mapOf("q1" to listOf(id)), marked = setOf("q1"), currentQuestionId = "q2", pane = "questions",
                        passageIndex = 2, passageOffset = 17, questionIndex = 1, questionOffset = 41)
                })
            sets(db).saveDraft(draft)
            sets(db).saveDraft(session.draft.copy(revision = 1))
            db.close(); db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
            assertEquals(draft, sets(db).openDraft(draft.setId).draft)
            assertEquals(single, RoomReadingRepository.create(app, db).openDraft(single.asset.id))
            assertEquals(1, db.readingSetDao().backupDrafts().size)
        } finally { db.close(); app.deleteDatabase(name) }
    }

    @Test fun submitIsAtomicIdempotentAndDelayedSavesNeverRecreateSubmittedDraft() = exercise { db, repo ->
        val session = repo.openDraft("practice-set-01")
        val draft = session.draft.copy(revision = 1, passages = session.draft.passages.mapValues { (id, p) ->
            p.copy(answers = session.snapshot.assets.single { it.id == id }.questions.associate { it.id to it.correctAnswers })
        })
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_set BEFORE INSERT ON set_attempts BEGIN SELECT RAISE(ABORT, 'injected'); END")
        try { repo.submit(draft); fail("Expected failure") } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(session.draft, repo.openDraft(draft.setId).draft)
        assertTrue(db.readingSetDao().backupAttempts().isEmpty())
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_set")
        val results = awaitAll(async { repo.submit(draft) }, async { repo.submit(draft) })
        assertEquals(results.first(), results.last())
        assertEquals(40.0, results.first().correct, 0.0)
        repo.saveDraft(draft.copy(revision = 20))
        assertTrue(db.readingSetDao().backupDrafts().isEmpty())
        assertTrue(db.readingDao().backupAttempts().isEmpty())
        assertEquals("set", db.readingDao().history().first().single().kind)
        assertEquals(1, db.readingDao().history().first().size)
    }

    @Test fun changedCatalogKeepsFrozenDraftHistoryAndSharesOriginalAnnotationVersion() = exercise { db, repo ->
        val session = repo.openDraft("practice-set-02")
        val original = session.snapshot.assets.first()
        RoomAnnotationRepository(db).create(original, AnnotationContent.anchor(original, 0, 0, 4), "shared", "shared-set-note")
        val single = RoomReadingRepository.create(app, db).openDraft(original.id)
        assertEquals(AnnotationContent.versionId(single.asset), AnnotationContent.versionId(original))
        val changed = original.copy(title = "Updated title", source = original.source.copy(sha256 = "a".repeat(64)),
            groups = original.groups.map { g -> g.copy(questions = g.questions.map { it.copy(correctAnswers = listOf("changed")) }) })
        val updated = session.snapshot.copy(definition = session.snapshot.definition.copy(assetSha256 = session.snapshot.definition.assetSha256 + (original.id to changed.source.sha256)),
            assets = listOf(changed) + session.snapshot.assets.drop(1))
        val newer = RoomReadingSetRepository(db) { listOf(updated) }
        assertEquals(session, newer.openDraft(session.draft.setId))
        val draft = session.draft.updated(session.draft.passageDraft().copy(answers = mapOf("q1" to listOf("FALSE")), revision = 1))
        val result = newer.submit(draft)
        assertEquals(1.0, result.correct, 0.0)
        assertEquals(original, result.snapshot.assets.first())
        assertEquals(updated, newer.openDraft(draft.setId).snapshot)
        assertEquals(result, newer.attempt(result.id))
        assertEquals("shared-set-note", db.annotationDao().backupAnnotations().single().id)
        assertEquals(1, db.annotationDao().backupVersions().size)
    }

    @Test fun mixedDeletionUsesTypeAndRollsBackBothTablesOnFailure() = exercise { db, repo ->
        val single = RoomReadingRepository.create(app, db)
        val one = single.submit(single.openDraft("p1-high-24").draft)
        val session = repo.openDraft("practice-set-01")
        db.readingSetDao().removeDraft(session.draft.id)
        val draft = session.draft.copy(id = one.id)
        db.readingSetDao().insertDraft(SetDraftEntity(draft.setId, draft.id, draft.revision, draft.startedAt,
            EvoJson.encodeToString(draft), EvoJson.encodeToString(session.snapshot)))
        repo.submit(draft)
        val entries = single.history.first()
        assertEquals(2, entries.map { it.key }.toSet().size)
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_delete BEFORE DELETE ON set_attempts BEGIN SELECT RAISE(ABORT, 'injected'); END")
        try { single.deleteHistory(entries); fail("Expected rollback") } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(entries, single.history.first())
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_delete")
        assertEquals(1, single.deleteHistory(entries.filter { it.kind == "set" }))
        assertEquals(one, single.attempt(one.id))
        assertEquals(1, single.deleteHistory(entries))
        assertTrue(single.history.first().isEmpty())
    }

    @Test fun sixTablesRoundTripAndLegacyReplacementClearsSetsWithoutRewritingOldJson() = exercise { db, repo ->
        seedBackupFixture(db)
        repo.submit(repo.openDraft("practice-set-01").draft)
        repo.openDraft("practice-set-02")
        val backup = RoomBackupRepository(db).capture()
        val expectedMistakes = collectMistakes("set", backup.setAttempts.single().attemptJson).entries.size
        assertEquals(BackupCounts(1, 1, 2, 1, 1, 1, 1, expectedMistakes, 0, 0), backup.counts())
        assertEquals(backupFixture().drafts, backup.drafts)
        assertNull(backup.legacyFingerprint())
        val restore = RoomBackupRestoreRepository(db)
        val empty = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
        restore.replace(empty, restore.current().fingerprint)
        restore.replace(backup, restore.current().fingerprint)
        assertEquals(backup, RoomBackupRepository(db).capture())
        val before = restore.current()
        val draft = repo.openDraft("practice-set-02").draft
        repo.saveDraft(draft.copy(revision = 1, durationMs = 99))
        try { restore.replace(empty, before.fingerprint); fail("Set change must expire preview") } catch (_: StaleRestorePreview) {}
        val current = RoomBackupRepository(db).capture()
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_restore BEFORE INSERT ON set_attempts BEGIN SELECT RAISE(ABORT, 'injected'); END")
        try { restore.replace(backup, restore.current().fingerprint); fail("Expected rollback") } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(current, RoomBackupRepository(db).capture())
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_restore")
        restore.replace(backupFixture(), restore.current().fingerprint)
        assertEquals(backupFixture(), RoomBackupRepository(db).capture())
        try { repo.saveDraft(draft); fail("Obsolete session must fail") } catch (_: IllegalArgumentException) {}
    }
}
