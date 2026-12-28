package org.ielts.evo.android.domain

import java.time.Instant
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

/** Identity is an encoded tuple, not a delimiter-dependent concatenation. */
fun mistakeKey(vararg parts: String): String = EvoJson.encodeToString(parts.toList())

@Serializable
data class MistakeSourceSnapshot(val id: String, val kind: String, val attemptId: String,
    val title: String, val submittedAt: String, val attemptJson: String) {
    fun passages(): List<Attempt> = when (kind) {
        "passage" -> listOf(EvoJson.decodeFromString<Attempt>(attemptJson))
        "set" -> EvoJson.decodeFromString<SetAttempt>(attemptJson).let { value ->
            value.snapshot.definition.assetIds.map(value::passageAttempt)
        }
        else -> error("Unknown mistake source")
    }

    fun validate() {
        require(id == mistakeKey(kind, attemptId) && attemptId.isNotBlank())
        Instant.parse(submittedAt)
        when (kind) {
            "passage" -> {
                val value = EvoJson.decodeFromString<Attempt>(attemptJson)
                require(value.id == attemptId && value.submittedAt == submittedAt && value.asset.title == title)
                BackupSnapshot(emptyList(), listOf(BackupAttempt(value.id, value.asset.id, title, submittedAt,
                    value.score.correct, value.score.total, value.draft.durationMs, attemptJson)), emptyList(), emptyList()).validate()
            }
            "set" -> {
                val value = EvoJson.decodeFromString<SetAttempt>(attemptJson)
                value.validate()
                require(value.id == attemptId && value.submittedAt == submittedAt && value.snapshot.definition.title == title)
            }
            else -> error("Unknown mistake source")
        }
        passages().forEach { value ->
            require(value.score.comparisons.map { it.questionId } == value.asset.questions.map { it.id })
            require(value.asset.groups.map { it.id }.distinct().size == value.asset.groups.size)
        }
    }
}

@Serializable
data class MistakeEntry(val id: String, val sourceId: String, val assetId: String,
    val unitKind: String, val unitId: String, val wrongQuestionIds: List<String>) {
    fun original(source: MistakeSourceSnapshot) = source.passages().single { it.asset.id == assetId }
    fun group(source: MistakeSourceSnapshot): QuestionGroup {
        val asset = original(source).asset
        return when (unitKind) {
            "group" -> asset.groups.single { it.id == unitId && it.sharedSelection }
            "question" -> asset.groups.single { !it.sharedSelection && it.questions.any { q -> q.id == unitId } }
                .let { it.copy(questions = it.questions.filter { q -> q.id == unitId }) }
            else -> error("Unknown mistake unit")
        }
    }
    fun practiceAsset(source: MistakeSourceSnapshot) = original(source).asset.copy(groups = listOf(group(source)))
}

@Serializable
data class MistakeReviewDraft(val id: String, val mistakeId: String, val practice: Draft) {
    fun validate(entry: MistakeEntry, source: MistakeSourceSnapshot) {
        val asset = entry.practiceAsset(source)
        val ids = asset.questions.map { it.id }.toSet()
        require(id.isNotBlank() && id == practice.id && mistakeId == entry.id && practice.assetId == entry.assetId)
        require(practice.answers.keys.all { it in ids } && practice.marked.all { it in ids } && practice.currentQuestionId in ids)
        require(practice.pane in setOf("passage", "questions") && practice.durationMs >= 0 && practice.revision >= 0)
        require(listOf(practice.passageIndex, practice.passageOffset, practice.questionIndex, practice.questionOffset).all { it >= 0 })
        Instant.parse(practice.startedAt)
    }
}

@Serializable
data class MistakeReviewAttempt(val id: String, val mistakeId: String, val sequence: Long,
    val submittedAt: String, val draft: MistakeReviewDraft, val score: ScoreResult) {
    val allCorrect: Boolean get() = score.comparisons.isNotEmpty() && score.comparisons.all { it.isCorrect == true }
    fun validate(entry: MistakeEntry, source: MistakeSourceSnapshot) {
        draft.validate(entry, source)
        require(id == draft.id && mistakeId == entry.id && sequence > 0)
        Instant.parse(submittedAt)
        // Only new review results are verified against the frozen question rules. Original scores remain untouched.
        require(score == ReadingScorer.score(entry.practiceAsset(source), draft.practice.answers))
    }
}

data class CollectedMistakes(val source: MistakeSourceSnapshot, val entries: List<MistakeEntry>)

fun collectMistakes(kind: String, rawAttempt: String): CollectedMistakes {
    val source = when (kind) {
        "passage" -> EvoJson.decodeFromString<Attempt>(rawAttempt).let {
            MistakeSourceSnapshot(mistakeKey(kind, it.id), kind, it.id, it.asset.title, it.submittedAt, rawAttempt)
        }
        "set" -> EvoJson.decodeFromString<SetAttempt>(rawAttempt).let {
            MistakeSourceSnapshot(mistakeKey(kind, it.id), kind, it.id, it.snapshot.definition.title, it.submittedAt, rawAttempt)
        }
        else -> error("Unknown mistake source")
    }
    source.validate()
    val entries = source.passages().flatMap { attempt ->
        val wrong = attempt.score.comparisons.filter { it.isCorrect == false }.map { it.questionId }.toSet()
        attempt.asset.groups.flatMap { group ->
            val wrongIds = group.questions.map { it.id }.filter { it in wrong }
            fun entry(unitKind: String, unitId: String, ids: List<String>) = MistakeEntry(
                mistakeKey(source.id, attempt.asset.id, unitKind, unitId), source.id, attempt.asset.id, unitKind, unitId, ids)
            when {
                wrongIds.isEmpty() -> emptyList()
                group.sharedSelection -> listOf(entry("group", group.id, wrongIds))
                else -> wrongIds.map { entry("question", it, listOf(it)) }
            }
        }
    }
    return CollectedMistakes(source, entries)
}
