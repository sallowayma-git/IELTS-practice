package org.ielts.evo.android

import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class MistakeReviewTest {
    private val time = "2026-12-28T00:00:00Z"
    private val asset = ReadingAsset(1, "asset", "Frozen passage", "P1", "high", SourceInfo("commit", "path", "hash"),
        listOf(ContentBlock(text = "Original passage 😀")), listOf(
            QuestionGroup("g1", "completion", emptyList(), listOf(
                Question("q1", "1", "One", "text", correctAnswers = listOf("water"), explanation = "First explanation"),
                Question("q2", "2", "Two", "text", correctAnswers = listOf("stone"), explanation = "Second explanation"))),
            QuestionGroup("g2", "multiple_choice", emptyList(), listOf(
                Question("q3", "3", "Three", "select", correctAnswers = listOf("A")),
                Question("q4", "4", "Four", "select", correctAnswers = listOf("C"))),
                options = listOf(Choice("A", "Alpha"), Choice("B", "Beta"), Choice("C", "Gamma")), selectionLimit = 2, sharedSelection = true)))
    private fun attempt(id: String = "original", answers: Map<String, List<String>> = emptyMap(), content: ReadingAsset = asset): Attempt {
        val draft = Draft(id, content.id, time, answers, currentQuestionId = "q1")
        return Attempt(id, draft, time, content, ReadingScorer.score(content, answers))
    }
    private fun collected(value: Attempt = attempt()) = collectMistakes("passage", EvoJson.encodeToString(value))
    private fun snapshot(value: Attempt = attempt()): BackupSnapshot = BackupSnapshot(emptyList(), listOf(BackupAttempt(value.id,
        value.asset.id, value.asset.title, time, value.score.correct, value.score.total, 0, " \n" + EvoJson.encodeToString(value))), emptyList(), emptyList())

    @Test fun incorrectAndUnansweredAreCollectedOncePerIndependentUnit() {
        val original = attempt(answers = mapOf("q1" to listOf("water"), "q2" to listOf("wrong"), "q3" to listOf("A")))
        val result = collected(original)
        assertEquals(listOf("q2", "g2"), result.entries.map { it.unitId })
        assertEquals(listOf("q4"), result.entries.last().wrongQuestionIds)
        assertEquals(listOf("q3", "q4"), result.entries.last().group(result.source).questions.map { it.id })
        assertEquals(original, result.source.passages().single())
        assertEquals(3, collected().entries.size)
        assertTrue(collected(attempt(answers = mapOf("q1" to listOf("water"), "q2" to listOf("stone"),
            "q3" to listOf("C"), "q4" to listOf("A")))).entries.isEmpty())
    }

    @Test fun collectionHonorsStoredScoreInsteadOfRegradingHistory() {
        val value = attempt(answers = mapOf("q1" to listOf("water")))
        val frozen = value.copy(score = value.score.copy(correct = 0.0, accuracy = 0.0, percentage = 0,
            comparisons = value.score.comparisons.map { it.copy(isCorrect = false) }))
        val result = collected(frozen)
        assertTrue(result.entries.any { it.unitId == "q1" })
        assertEquals(frozen.score, result.source.passages().single().score)
    }

    @Test fun originalAttemptsAndContentVersionsHaveIndependentFrozenIdentities() {
        val first = collected()
        val second = collected(attempt(id = "other", content = asset.copy(passage = listOf(ContentBlock(text = "Updated")))))
        assertTrue(first.entries.map { it.id }.intersect(second.entries.map { it.id }.toSet()).isEmpty())
        assertEquals("Original passage 😀", first.source.passages().single().asset.passage.single().text)
        assertNotEquals(mistakeKey("a:b", "c"), mistakeKey("a", "b:c"))
    }

    @Test fun sharedRetryScoresFullGroupWithoutChangingOriginalResponseOrScore() {
        val original = collected()
        val entry = original.entries.last()
        val draft = MistakeReviewDraft("retry", entry.id, Draft("retry", asset.id, time,
            answers = mapOf("q3" to listOf("C"), "q4" to listOf("A")), currentQuestionId = "q3"))
        val score = ReadingScorer.score(entry.practiceAsset(original.source), draft.practice.answers)
        val result = MistakeReviewAttempt("retry", entry.id, 1, time, draft, score)
        result.validate(entry, original.source)
        assertEquals(2.0, result.score.correct, 0.0); assertTrue(result.allCorrect)
        assertEquals(0.0, original.source.passages().single().score.correct, 0.0)
        val duplicate = draft.copy(practice = draft.practice.copy(answers = mapOf("q3" to listOf("A"), "q4" to listOf("A"))))
        assertEquals(1.0, ReadingScorer.score(entry.practiceAsset(original.source), duplicate.practice.answers).correct, 0.0)
    }

    @Test fun legacyBackfillIsDeterministicAndDoesNotRewriteOriginalRows() {
        val old = snapshot()
        val normalized = old.backfillMistakes()
        normalized.validate()
        assertEquals(3, normalized.mistakes.size)
        assertEquals(old.attempts, normalized.attempts)
        assertEquals(normalized, old.backfillMistakes())
        assertNotNull(normalized.version2Fingerprint()); assertNotNull(normalized.legacyFingerprint())
        val deleted = normalized.copy(mistakes = normalized.mistakes.drop(1))
        assertNull(deleted.version2Fingerprint()); assertNull(deleted.legacyFingerprint())
        assertNotEquals(normalized.fingerprint(), deleted.fingerprint())
    }

    @Test fun sourceDeletionAndMistakeDeletionSurviveExactFormatThreeRoundTrip() = runBlocking {
        val original = snapshot().backfillMistakes()
        val deleted = original.copy(attempts = emptyList(), mistakes = original.mistakes.drop(1))
        deleted.validate()
        val directory = Files.createTempDirectory("mistake-v3").toFile()
        try {
            val file = File(directory, "backup.zip")
            val manifest = BackupArchive.write(file, deleted, time, "app", "0.3.0-beta.2", 9)
            assertEquals(5, manifest.formatVersion); assertEquals(6, manifest.databaseVersion)
            val importer = FileBackupImporter(File(directory, "staging"), BackupSource { file.inputStream() }, "app")
            assertEquals(deleted.canonical(), importer.prepare("source").snapshot)
        } finally { directory.walkBottomUp().forEach { it.delete() } }
    }

    @Test fun invalidNewRelationshipsAndDraftReferencesAreRejected() {
        val data = snapshot().backfillMistakes()
        fun reject(value: BackupSnapshot) { try { value.validate(); fail("Expected invalid backup") } catch (_: IllegalArgumentException) {} }
        reject(data.copy(mistakeSources = emptyList()))
        reject(data.copy(mistakes = data.mistakes + data.mistakes))
        reject(data.copy(mistakes = data.mistakes.map { it.copy(sourceId = "missing") }))
        reject(data.copy(mistakeSources = data.mistakeSources.map { it.copy(id = "wrong") }))
    }

    @Test fun wholeSetCollectionScopesRepeatedQuestionIdsToPassagesAndSources() {
        fun text(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
        val pack = EvoJson.decodeFromString<ReadingPack>(text("reading/pack.json"))
        val definition = EvoJson.decodeFromString<ReadingSetCatalog>(text("reading/sets.json")).sets.first()
        val set = ReadingSetSnapshot(definition, definition.assetIds.map { id -> pack.assets.single { it.id == id } })
        val draft = SetDraft("original", definition.id, time, set.assets.associate { it.id to SetPassageState(currentQuestionId = "q1") }, set.assets.first().id)
        val attempt = ReadingSetScorer.score(set, draft, time)
        val result = collectMistakes("set", EvoJson.encodeToString(attempt))
        assertEquals(40, result.entries.sumOf { it.wrongQuestionIds.size })
        assertEquals(3, result.entries.map { it.assetId }.distinct().size)
        assertEquals(result.entries.size, result.entries.map { it.id }.distinct().size)
        assertNotEquals(collected().source.id, result.source.id)
    }
}
