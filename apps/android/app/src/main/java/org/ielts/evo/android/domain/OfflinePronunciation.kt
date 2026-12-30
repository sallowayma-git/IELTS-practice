package org.ielts.evo.android.domain

import kotlinx.coroutines.flow.Flow

data class PronunciationCatalog(val voices: List<DictationVoice>, val preferred: DictationVoice?, val unavailableEngines: Int = 0)
sealed interface PronunciationEvent {
    val request: String
    data class Started(override val request: String) : PronunciationEvent
    data class Completed(override val request: String, val voice: DictationVoice, val audioBytes: Long,
        val nonzeroBytes: Long) : PronunciationEvent
    data class Failed(override val request: String, val reason: String) : PronunciationEvent
}

/** Implementations must never download a voice or substitute an unavailable saved voice. */
interface OfflinePronunciation {
    val events: Flow<PronunciationEvent>
    suspend fun discover(): PronunciationCatalog
    suspend fun select(voice: DictationVoice): DictationVoice
    suspend fun play(request: String, text: String)
    fun foreground(value: Boolean)
    fun stop()
    fun close()
}

object OfflineVoicePolicy {
    fun eligible(language: String, network: Boolean, features: Set<String>) =
        language in setOf("en", "eng") && !network && "notInstalled" !in features

    fun preferred(voices: List<DictationVoice>, defaultEngine: String?, currentName: String?): DictationVoice? =
        voices.firstOrNull { it.engine == defaultEngine && it.name == currentName } ?: voices.sortedWith(
            compareBy<DictationVoice> { when (java.util.Locale.forLanguageTag(it.locale).country) { "GB" -> 0; "US" -> 1; else -> 2 } }
                .thenBy { it.engine }.thenBy { it.name }).firstOrNull()
}
