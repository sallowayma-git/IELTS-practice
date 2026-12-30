package org.ielts.evo.android.domain

import java.time.Instant
import java.util.Locale
import java.util.UUID
import java.text.Normalizer
import kotlin.random.Random
import kotlinx.serialization.Serializable

/** Policy 1 is frozen: NFC + Unicode White_Space collapse + locale-neutral case. */
object DictationComparison {
    const val VERSION = 1
    const val MAX_WORD_LENGTH = 4000
    private val whitespace = Regex("[\\t\\n\\u000B\\f\\r \\u0085\\u00A0\\u1680\\u2000-\\u200A\\u2028\\u2029\\u202F\\u205F\\u3000]+")
    fun normalize(value: String) = Normalizer.normalize(value, Normalizer.Form.NFC).lowercase(Locale.ROOT)
        .replace(whitespace, " ").trim(' ')
    fun correct(word: String, input: String) = normalize(input).isNotEmpty() && normalize(word) == normalize(input)
}

@Serializable
data class DictationVoice(val engine: String, val engineLabel: String, val engineVersion: String,
    val name: String, val locale: String) {
    fun validate() {
        require(listOf(engine, engineLabel, engineVersion, name, locale).all { it.isNotBlank() })
        require(Locale.forLanguageTag(locale).language in setOf("en", "eng")) { "An English voice is required" }
    }
}

@Serializable
data class DictationItem(val key: String, val entries: List<VocabularyEntry>) {
    val word: String get() = entries.first().word
    fun validate() {
        require(entries.isNotEmpty() && entries.map { it.id }.distinct().size == entries.size)
        entries.forEach { it.validate(); require(DictationComparison.normalize(it.word) == key) }
        require(key.isNotBlank() && word.length <= DictationComparison.MAX_WORD_LENGTH)
    }
}

object DictationSelection {
    fun items(entries: List<VocabularyEntry>, count: Int? = null, random: Random = Random.Default): List<DictationItem> {
        require(entries.isNotEmpty() && entries.map { it.id }.distinct().size == entries.size)
        require(count == null || count in setOf(10, 20))
        val groups = entries.sortedWith(compareByDescending<VocabularyEntry> { Instant.parse(it.createdAt) }.thenBy { it.id })
            .groupBy { DictationComparison.normalize(it.word) }
            .map { (key, values) -> DictationItem(key, values).also { it.validate() } }
        return groups.shuffled(random).take(count ?: groups.size)
    }
}

@Serializable
data class DictationAnswer(val input: String, val unknown: Boolean, val correct: Boolean, val submittedAt: String)

@Serializable
data class DictationProgress(val input: String = "", val plays: Int = 0, val voice: DictationVoice? = null,
    val answer: DictationAnswer? = null)

@Serializable
data class DictationDraft(val id: String, val items: List<DictationItem>, val progress: List<DictationProgress>,
    val voice: DictationVoice, val createdAt: String, val updatedAt: String, val index: Int = 0,
    val durationMs: Long = 0, val revision: Long = 0, val paused: Boolean = false,
    val policyVersion: Int = DictationComparison.VERSION) {
    val current: DictationProgress get() = progress[index]
    val feedback: Boolean get() = current.answer != null
    val complete: Boolean get() = progress.all { it.answer != null }
    val correct: Int get() = progress.count { it.answer?.correct == true }
    fun validate(completed: Boolean = false) {
        require(UUID.fromString(id).toString() == id)
        require(policyVersion == DictationComparison.VERSION && revision >= 0 && durationMs >= 0)
        require(Instant.parse(updatedAt) >= Instant.parse(createdAt))
        voice.validate()
        require(items.isNotEmpty() && items.size == progress.size && index in items.indices)
        require(items.map { it.key }.distinct().size == items.size)
        require(items.flatMap { it.entries }.map { it.id }.let { it.size == it.distinct().size })
        items.forEach { it.validate() }
        progress.forEachIndexed { i, value ->
            require(value.plays >= 0 && ((value.plays == 0) == (value.voice == null)))
            value.voice?.validate()
            if (i < index) require(value.answer != null)
            if (i > index) require(value == DictationProgress())
            value.answer?.let { answer ->
                require(value.plays > 0 && answer.input == value.input)
                val submitted = Instant.parse(answer.submittedAt)
                require(submitted >= Instant.parse(createdAt) && submitted <= Instant.parse(updatedAt))
                require(answer.correct == (!answer.unknown && DictationComparison.correct(items[i].word, answer.input)))
            }
        }
        require(complete == completed)
        if (completed) require(index == items.lastIndex)
    }

    fun revise(at: String = Instant.now().toString()): DictationDraft = copy(
        revision = Math.addExact(revision, 1), updatedAt = maxOf(Instant.parse(updatedAt), Instant.parse(at)).toString())

    fun input(value: String): DictationDraft {
        require(!feedback)
        return copy(progress = progress.toMutableList().also { it[index] = current.copy(input = value) }).revise()
    }

    fun heard(actual: DictationVoice): DictationDraft {
        require(!feedback); actual.validate()
        return copy(progress = progress.toMutableList().also {
            it[index] = current.copy(plays = Math.addExact(current.plays, 1), voice = actual)
        }).revise()
    }

    fun answered(unknown: Boolean, at: String = Instant.now().toString()): DictationDraft {
        require(!feedback && current.plays > 0)
        val changed = revise(at)
        val answer = DictationAnswer(current.input, unknown,
            !unknown && DictationComparison.correct(items[index].word, current.input), changed.updatedAt)
        return changed.copy(progress = progress.toMutableList().also { it[index] = current.copy(answer = answer) })
    }

    fun next(): DictationDraft {
        require(feedback && index < items.lastIndex)
        return copy(index = index + 1).revise()
    }
}

@Serializable
data class DictationAttempt(val id: String, val submittedAt: String, val draft: DictationDraft) {
    val correct: Int get() = draft.correct
    val total: Int get() = draft.items.size
    fun validate() {
        draft.validate(completed = true)
        require(id == draft.id && submittedAt == draft.updatedAt && submittedAt == draft.progress.last().answer?.submittedAt)
    }
}
