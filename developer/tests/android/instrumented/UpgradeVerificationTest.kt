package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.zip.ZipFile
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** Read the original beta.5 APK's own seed archive, never a rebuilt fixture. */
internal fun originalStatisticsSnapshot(): BackupSnapshot {
    val app = ApplicationProvider.getApplicationContext<EvoApplication>()
    val file = File(app.filesDir, "statistics-roundtrip.zip")
    val manifest = BackupArchive.verify(file)
    assertEquals("0.3.0-beta.5", manifest.versionName)
    assertEquals(12, manifest.versionCode)
    return ZipFile(file).use { zip ->
        zip.getInputStream(zip.getEntry("learning-data.json")).bufferedReader().use {
            EvoJson.decodeFromString<BackupSnapshot>(it.readText())
        }
    }.also { it.validate(); assertEquals(manifest.counts, it.counts()) }
}

/** Only reads records seeded by the original distributed APK. No reset or seed. */
class UpgradeVerificationTest {
    @Test fun statisticsRecordsRemainReadable() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        require(InstrumentationRegistry.getArguments().getString("upgradeBaseline") == "p4-beta5")
        val original = originalStatisticsSnapshot()
        assertEquals(7, app.database.openHelper.readableDatabase.version)
        assertEquals(original, app.backups.capture())
        val facts = app.statistics.facts.first()
        val stats = LearningStatisticsCalculator.calculate(facts, StatisticsRange.ALL,
            Instant.parse("2027-01-01T12:00:00Z"), ZoneId.of("UTC"))
        assertEquals(original.vocabularyStudy.size, stats.vocabularyViews)
        assertEquals(original.vocabularyStudy.sumOf { it.durationMs }, stats.vocabularyDurationMs)
        assertEquals(original.reviewAttempts.size, stats.review.count)
        assertEquals(original.dictationAttempts.size, stats.dictation.count)
        assertEquals(original, app.backups.capture())
    }
    @Test fun dictationRecordsRemainReadable() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        require(InstrumentationRegistry.getArguments().getString("upgradeBaseline") == "p4-beta4")
        val original = EvoJson.decodeFromString<BackupSnapshot>(File(app.filesDir, "dictation-process-expected.json").readText())
        assertEquals(7, app.database.openHelper.readableDatabase.version)
        assertEquals(original, app.backups.capture())
        original.dictationDrafts.forEach { assertEquals(EvoJson.decodeFromString<DictationDraft>(it.draftJson), app.dictation.load(it.id)) }
        assertTrue(app.database.vocabularyStudyDao().records().isEmpty())
        assertEquals(original, app.backups.capture())
    }
    @Test fun vocabularyRecordsRemainReadable() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        require(InstrumentationRegistry.getArguments().getString("upgradeBaseline") == "p4-beta3")
        val original = EvoJson.decodeFromString<BackupSnapshot>(File(app.filesDir, "vocabulary-process.json").readText())
        assertEquals(7, app.database.openHelper.readableDatabase.version)
        assertEquals(original, app.backups.capture())
        original.vocabulary.forEach { row -> assertEquals(EvoJson.decodeFromString<VocabularyEntry>(row.entryJson), app.vocabulary.get(row.id)) }
        assertTrue(app.database.dictationDao().drafts().isEmpty()); assertTrue(app.database.dictationDao().attempts().isEmpty())
    }
    @Test fun mistakeRecordsRemainReadable() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        require(InstrumentationRegistry.getArguments().getString("upgradeBaseline") == "p4-beta2")
        val original = EvoJson.decodeFromString<BackupSnapshot>(File(app.filesDir, "mistake-process.json").readText())
        assertEquals(7, app.database.openHelper.readableDatabase.version)
        assertEquals(original, app.backups.capture()); assertTrue(app.database.vocabularyDao().backup().isEmpty())
        val saved = EvoJson.decodeFromString<MistakeReviewDraft>(original.reviewDrafts.single().draftJson)
        val detail = app.mistakes.detail(saved.mistakeId)
        assertEquals(saved, detail.draft); assertFalse(detail.sourceAvailable); assertEquals(1, detail.attempts.size)
        assertEquals(original, app.backups.capture())
    }
    @Test fun wholeSetRecordsRemainReadable() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        require(InstrumentationRegistry.getArguments().getString("upgradeBaseline") == "p4-beta1")
        val original = EvoJson.decodeFromString<BackupSnapshot>(File(app.filesDir, "reading-set-process.json").readText())
        assertEquals(7, app.database.openHelper.readableDatabase.version)
        assertEquals(original.backfillMistakes(), app.backups.capture())
        val row = original.setDrafts.single()
        assertEquals(EvoJson.decodeFromString<SetDraft>(row.draftJson), app.sets.openDraft(row.setId).draft)
        original.setAttempts.forEach { assertEquals(EvoJson.decodeFromString<SetAttempt>(it.attemptJson), app.sets.attempt(it.id)) }
        for (entry in app.mistakes.mistakes.first()) {
            val detail = app.mistakes.detail(entry.entry.id)
            assertTrue(detail.sourceAvailable); assertTrue(detail.attempts.isEmpty()); assertNull(detail.draft)
        }
        assertEquals(original.backfillMistakes(), app.backups.capture())
    }
    @Test fun persistedRecordsRemainReadable() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val baseline = InstrumentationRegistry.getArguments().getString("upgradeBaseline")
        require(baseline in setOf("p1", "p2-04", "p2-05", "p2-beta2", "p3-beta3", "p3-beta4", "p3-beta5", "p3-stable"))
        assertEquals(7, app.database.openHelper.readableDatabase.version)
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
