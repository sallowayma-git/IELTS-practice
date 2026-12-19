package org.ielts.evo.android.domain

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

val EvoJson = Json { ignoreUnknownKeys = false; encodeDefaults = true }

@Serializable
data class Emphasis(val start: Int, val end: Int, val bold: Boolean = false, val italic: Boolean = false)

@Serializable
data class ContentBlock(val kind: String = "paragraph", val text: String, val spans: List<Emphasis> = emptyList())

@Serializable
data class Choice(val value: String, val label: String)

@Serializable
data class Question(
    val id: String,
    val displayNumber: String,
    val prompt: String,
    val control: String,
    val options: List<Choice> = emptyList(),
    val correctAnswers: List<String>,
    val matchMode: String = "single",
    val weight: Double = 1.0,
    val explanation: String = "",
)

@Serializable
data class QuestionGroup(
    val id: String,
    val kind: String,
    val blocks: List<ContentBlock>,
    val questions: List<Question>,
    val options: List<Choice> = emptyList(),
    val selectionLimit: Int = 1,
    val allowOptionReuse: Boolean = true,
    val sharedSelection: Boolean = false,
)

@Serializable
data class SourceInfo(val commit: String, val path: String, val sha256: String)

@Serializable
data class ReadingAsset(
    val schemaVersion: Int,
    val id: String,
    val title: String,
    val category: String,
    val frequency: String,
    val source: SourceInfo,
    val passage: List<ContentBlock>,
    val groups: List<QuestionGroup>,
) {
    val questions: List<Question> get() = groups.flatMap { it.questions }
}

@Serializable
data class ReadingPack(val schemaVersion: Int, val sourceCommit: String, val assets: List<ReadingAsset>)

@Serializable
data class Draft(
    val id: String,
    val assetId: String,
    val startedAt: String,
    val answers: Map<String, List<String>> = emptyMap(),
    val marked: Set<String> = emptySet(),
    val currentQuestionId: String = "",
    val pane: String = "passage",
    val passageIndex: Int = 0,
    val passageOffset: Int = 0,
    val questionIndex: Int = 0,
    val questionOffset: Int = 0,
    val durationMs: Long = 0,
    val manuallyPaused: Boolean = false,
    val revision: Long = 0,
)

@Serializable
data class AnswerComparison(
    val questionId: String,
    val userAnswer: List<String>,
    val correctAnswer: List<String>,
    val isCorrect: Boolean?,
    val weight: Double,
)

@Serializable
data class ScoreResult(
    val correct: Double,
    val total: Double,
    val accuracy: Double,
    val percentage: Int,
    val comparisons: List<AnswerComparison>,
)

@Serializable
data class Attempt(
    val id: String,
    val draft: Draft,
    val submittedAt: String,
    val asset: ReadingAsset,
    val score: ScoreResult,
)
