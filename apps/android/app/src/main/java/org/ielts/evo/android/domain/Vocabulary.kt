package org.ielts.evo.android.domain

import java.text.Normalizer
import java.time.Instant
import java.util.Locale
import java.util.UUID
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

object VocabularyText {
    // Android's ICU regex engine does not implement the JVM (?U) flag. Freeze
    // Unicode White_Space explicitly so every supported API uses the same key.
    private val definitionWhitespace = Regex("[\\t\\n\\u000B\\f\\r \\u0085\\u00A0\\u1680\\u2000-\\u200A\\u2028\\u2029\\u202F\\u205F\\u3000]+")
    fun word(value: String) = Normalizer.normalize(value, Normalizer.Form.NFC)
        .trim { it.isWhitespace() || it == '\u0085' }.lowercase(Locale.ROOT)
    fun meaning(value: String) = Normalizer.normalize(value, Normalizer.Form.NFC).replace(definitionWhitespace, " ").trim()
    fun identity(word: String, meaning: String) = EvoJson.encodeToString(listOf(word(word), meaning(meaning)))
}

data class DictionarySense(val language: String, val text: String)

@Serializable
data class DictionaryEntry(
    val key: String, val word: String, val phonetic: String, val definition: String,
    val translation: String, val exchange: String,
    val sourceCommit: String = "39cfb9672c0906b63569e0453c2e6abfb9ab182a",
    val sourceSha256: String = "d1ecbdf9ee2b920afb6f430ca6b6bb9f559588cf0dff86e04bd255f9390843cc",
) {
    fun senses(): List<DictionarySense> = listOf("zh" to translation, "en" to definition).flatMap { (language, value) ->
        value.replace("\\n", "\n").lineSequence().map { it.trim() }.filter { it.isNotEmpty() }
            .map { DictionarySense(language, it) }.toList()
    }
    fun validate() {
        require(key.isNotBlank() && key == VocabularyText.word(word) && senses().isNotEmpty())
        require(sourceCommit.matches(Regex("[a-f0-9]{40}")) && sourceSha256.matches(Regex("[a-f0-9]{64}")))
    }
}

@Serializable
data class VocabularyContextSnapshot(
    val assetId: String, val title: String, val versionId: String, val schemaVersion: Int,
    val source: SourceInfo, val blockIndex: Int, val text: String, val start: Int, val end: Int, val quote: String,
) {
    val identity: String get() = EvoJson.encodeToString(listOf(versionId, blockIndex.toString(), start.toString(), end.toString()))
    fun validate() {
        require(assetId.isNotBlank() && title.isNotBlank() && versionId.matches(Regex("[a-f0-9]{64}")))
        require(schemaVersion == 1 && source.sha256.matches(Regex("[a-f0-9]{64}")) && source.commit.isNotBlank() && source.path.isNotBlank())
        require(blockIndex >= 0 && start >= 0 && start < end && end <= text.length)
        fun boundary(index: Int) = index == 0 || index == text.length || !(text[index - 1].isHighSurrogate() && text[index].isLowSurrogate())
        require(boundary(start) && boundary(end) && quote.isNotBlank() && text.substring(start, end) == quote)
    }
    companion object {
        fun capture(asset: ReadingAsset, blockIndex: Int, start: Int, end: Int): VocabularyContextSnapshot {
            val anchor = AnnotationContent.anchor(asset, blockIndex, minOf(start, end), maxOf(start, end))
            return VocabularyContextSnapshot(asset.id, asset.title, AnnotationContent.versionId(asset), asset.schemaVersion,
                asset.source, blockIndex, asset.passage[blockIndex].text, anchor.start, anchor.end, anchor.quote).also { it.validate() }
        }
    }
}

@Serializable
data class VocabularyEntry(
    val id: String, val word: String, val meaning: String, val note: String,
    val dictionary: DictionaryEntry? = null, val contexts: List<VocabularyContextSnapshot> = emptyList(),
    val createdAt: String, val updatedAt: String, val revision: Long = 0,
) {
    val identity: String get() = VocabularyText.identity(word, meaning)
    fun validate() {
        require(UUID.fromString(id).toString() == id && VocabularyText.word(word).isNotBlank() && VocabularyText.meaning(meaning).isNotBlank())
        require(revision >= 0 && Instant.parse(updatedAt) >= Instant.parse(createdAt))
        dictionary?.let { it.validate(); require(it.key == VocabularyText.word(word)) }
        contexts.forEach { it.validate() }
        require(contexts.map { it.identity }.distinct().size == contexts.size)
        // A version/block names one frozen paragraph, even when several ranges were collected.
        require(contexts.groupBy { it.versionId to it.blockIndex }.values.all { group ->
            group.all { it.assetId == group[0].assetId && it.title == group[0].title && it.source == group[0].source && it.text == group[0].text }
        })
    }
}
