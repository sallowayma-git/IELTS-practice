package org.ielts.evo.android.domain

import java.time.Instant
import kotlin.math.roundToInt
import kotlinx.serialization.Serializable

@Serializable
data class ReadingSetDefinition(
    val id: String, val title: String, val assetIds: List<String>,
    val sourceCommit: String, val assetSha256: Map<String, String>,
)

@Serializable
data class ReadingSetCatalog(val schemaVersion: Int, val sets: List<ReadingSetDefinition>)

@Serializable
data class ReadingSetSnapshot(val definition: ReadingSetDefinition, val assets: List<ReadingAsset>) {
    fun validate() {
        require(definition.id.isNotBlank() && definition.title.isNotBlank())
        require(assets.size == 3 && assets.map { it.id } == definition.assetIds && definition.assetIds.toSet().size == 3)
        require(assets.map { it.category } == listOf("P1", "P2", "P3"))
        require(assets.map { it.questions.size } == listOf(13, 13, 14))
        require(definition.assetSha256.keys == definition.assetIds.toSet())
        require(assets.flatMap { it.questions }.map { it.displayNumber } == (1..40).map(Int::toString))
        assets.forEach { asset ->
            require(asset.schemaVersion == 1 && asset.source.commit == definition.sourceCommit)
            require(asset.source.sha256 == definition.assetSha256[asset.id])
            require(asset.questions.map { it.id }.toSet().size == asset.questions.size)
            require(asset.questions.all { it.weight == 1.0 && it.correctAnswers.isNotEmpty() && it.explanation.isNotBlank() })
        }
    }
}

@Serializable
data class SetPassageState(
    val answers: Map<String, List<String>> = emptyMap(), val marked: Set<String> = emptySet(),
    val currentQuestionId: String, val pane: String = "passage",
    val passageIndex: Int = 0, val passageOffset: Int = 0,
    val questionIndex: Int = 0, val questionOffset: Int = 0,
)

@Serializable
data class SetDraft(
    val id: String, val setId: String, val startedAt: String,
    val passages: Map<String, SetPassageState>, val activeAssetId: String,
    val durationMs: Long = 0, val manuallyPaused: Boolean = false, val revision: Long = 0,
) {
    val answeredCount: Int get() = passages.values.sumOf { p -> p.answers.values.count { it.any(String::isNotBlank) } }

    fun passageDraft(assetId: String = activeAssetId): Draft {
        val p = passages.getValue(assetId)
        return Draft(id, assetId, startedAt, p.answers, p.marked, p.currentQuestionId, p.pane,
            p.passageIndex, p.passageOffset, p.questionIndex, p.questionOffset, durationMs, manuallyPaused, revision)
    }

    fun updated(value: Draft): SetDraft {
        require(value.id == id && value.assetId == activeAssetId && value.startedAt == startedAt)
        return copy(passages = passages + (value.assetId to SetPassageState(value.answers, value.marked,
            value.currentQuestionId, value.pane, value.passageIndex, value.passageOffset, value.questionIndex, value.questionOffset)),
            durationMs = value.durationMs, manuallyPaused = value.manuallyPaused, revision = value.revision)
    }

    fun validate(snapshot: ReadingSetSnapshot) {
        snapshot.validate()
        require(id.isNotBlank() && setId == snapshot.definition.id && durationMs >= 0 && revision >= 0)
        Instant.parse(startedAt)
        require(passages.keys == snapshot.definition.assetIds.toSet() && activeAssetId in passages)
        snapshot.assets.forEach { asset ->
            val p = passages.getValue(asset.id)
            val ids = asset.questions.map { it.id }.toSet()
            require(p.answers.keys.all { it in ids } && p.marked.all { it in ids } && p.currentQuestionId in ids)
            require(p.pane in setOf("passage", "questions"))
            require(listOf(p.passageIndex, p.passageOffset, p.questionIndex, p.questionOffset).all { it >= 0 })
        }
    }
}

@Serializable
data class SetAttempt(
    val id: String, val draft: SetDraft, val submittedAt: String,
    val snapshot: ReadingSetSnapshot, val scores: Map<String, ScoreResult>,
    val correct: Double, val total: Double,
) {
    fun validate() {
        draft.validate(snapshot); Instant.parse(submittedAt)
        require(id == draft.id && scores.keys == snapshot.definition.assetIds.toSet())
        require(correct.isFinite() && total == 40.0 && correct in 0.0..total)
        require(correct == scores.values.sumOf { it.correct } && total == scores.values.sumOf { it.total })
        snapshot.assets.forEach { asset ->
            val score = scores.getValue(asset.id)
            require(score.correct.isFinite() && score.correct in 0.0..score.total && score.total == asset.questions.size.toDouble())
            require(score.comparisons.map { it.questionId } == asset.questions.map { it.id })
            require(score.accuracy == score.correct / score.total && score.percentage == (score.accuracy * 100).roundToInt())
            require(score.comparisons.all { it.weight == 1.0 && it.isCorrect != null })
            require(score.correct == score.comparisons.filter { it.isCorrect == true }.sumOf { it.weight })
        }
    }

    fun passageAttempt(assetId: String): Attempt = Attempt(id, draft.passageDraft(assetId), submittedAt,
        snapshot.assets.single { it.id == assetId }, scores.getValue(assetId))
}

object ReadingSetScorer {
    fun score(snapshot: ReadingSetSnapshot, draft: SetDraft, submittedAt: String): SetAttempt {
        draft.validate(snapshot)
        val scores = snapshot.assets.associate { it.id to ReadingScorer.score(it, draft.passages.getValue(it.id).answers) }
        return SetAttempt(draft.id, draft, submittedAt, snapshot, scores, scores.values.sumOf { it.correct },
            scores.values.sumOf { it.total }).also { it.validate() }
    }
}
