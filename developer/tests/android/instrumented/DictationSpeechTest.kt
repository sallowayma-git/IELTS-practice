package org.ielts.evo.android

import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import java.io.File
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import org.ielts.evo.android.data.AndroidOfflinePronunciation
import org.ielts.evo.android.domain.*
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

/** The runner prepares the pinned official eSpeak APK and disables every network transport. */
class DictationSpeechTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private suspend fun engine(): AndroidOfflinePronunciation = withContext(Dispatchers.Main) {
        AndroidOfflinePronunciation(app).also { pronunciation ->
            pronunciation.foreground(true)
            val catalog = pronunciation.discover()
            val voice = catalog.voices.first { it.engine == "com.reecedunn.espeak" && it.locale == "en-GB" }
            assertEquals("1.52.0", voice.engineVersion)
            assertEquals(voice, pronunciation.select(voice))
        }
    }
    @Test fun installedEnglishVoiceProducesNonemptyAudioAndCompletesReplayOffline() = runBlocking {
        val pronunciation = engine()
        try {
            val observations = mutableListOf<PronunciationEvent.Completed>()
            repeat(2) { index ->
                val request = "offline-proof-$index"
                withContext(Dispatchers.Main) { pronunciation.play(request, "Independent offline vocabulary dictation") }
                val completed = withTimeout(30_000) { pronunciation.events.first { it is PronunciationEvent.Completed || it is PronunciationEvent.Failed } }
                assertTrue(completed.toString(), completed is PronunciationEvent.Completed)
                completed as PronunciationEvent.Completed
                assertEquals(request, completed.request); assertTrue(completed.audioBytes > 0); assertTrue(completed.nonzeroBytes > 0)
                assertEquals("com.reecedunn.espeak", completed.voice.engine); observations += completed
            }
            val directory = File(app.getExternalFilesDir(null), "dictation").apply { mkdirs() }
            val report = JSONObject().put("engine", observations[0].voice.engine).put("version", observations[0].voice.engineVersion)
                .put("locale", observations[0].voice.locale).put("voice", observations[0].voice.name)
                .put("completedRequests", observations.size).put("audioBytes", observations.sumOf { it.audioBytes })
                .put("nonzeroBytes", observations.sumOf { it.nonzeroBytes })
            File(directory, "offline-tts.json").writeText(report.toString(2))
        } finally { withContext(Dispatchers.Main) { pronunciation.close() } }
    }
    @Test fun foregroundNoisyAndAudioFocusInterruptionsStopRealPlayback() = runBlocking {
        val pronunciation = engine()
        val audio = app.getSystemService(AudioManager::class.java)
        val competing = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
            .setOnAudioFocusChangeListener({}, Handler(Looper.getMainLooper())).build()
        try {
            for (reason in listOf("background", "headphones", "focus")) {
                withContext(Dispatchers.Main) { pronunciation.foreground(true); pronunciation.play(reason, "Long running offline speech. ".repeat(100)) }
                withTimeout(30_000) { pronunciation.events.first { it is PronunciationEvent.Started && it.request == reason } }
                when (reason) {
                    "background" -> withContext(Dispatchers.Main) { pronunciation.foreground(false) }
                    "headphones" -> withContext(Dispatchers.IO) {
                        val output = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation()).executeShellCommand(
                            "su 0 am broadcast -a android.media.AUDIO_BECOMING_NOISY -p ${app.packageName}")
                        check(output.contains("Broadcast completed")) { output }
                    }
                    else -> withContext(Dispatchers.Main) { assertEquals(AudioManager.AUDIOFOCUS_REQUEST_GRANTED, audio.requestAudioFocus(competing)) }
                }
                val result = withTimeout(10_000) { pronunciation.events.first { it is PronunciationEvent.Completed || it is PronunciationEvent.Failed } }
                assertTrue(result.toString(), result is PronunciationEvent.Failed); assertEquals(reason, result.request)
                audio.abandonAudioFocusRequest(competing)
            }
        } finally { withContext(Dispatchers.Main) { audio.abandonAudioFocusRequest(competing); pronunciation.close() } }
    }
    @Test fun missingExplicitEngineCannotFallBackToInstalledDefault() = runBlocking {
        val pronunciation = withContext(Dispatchers.Main) { AndroidOfflinePronunciation(app, initializationTimeoutMs = 1000) }
        try {
            val voice = DictationVoice("missing.evo.engine", "Missing", "1", "en-GB", "en-GB")
            assertTrue(runCatching { withContext(Dispatchers.Main) { pronunciation.select(voice) } }.isFailure)
        } finally { withContext(Dispatchers.Main) { pronunciation.close() } }
    }
}
