package org.ielts.evo.android

import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.AndroidOfflinePronunciation
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** Host-observed checkpoints are killed, never counted as passing test executions. */
class DictationProcessTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val stage get() = requireNotNull(InstrumentationRegistry.getArguments().getString("dictationStage"))
    private val signal get() = File(app.filesDir, "dictation-test-ready")
    private val expected get() = File(app.filesDir, "dictation-process-expected.json")
    @Test fun seed() = runBlocking {
        app.database.clearAllTables(); seedBackupFixture(app.database, thirteenTableFixture())
        app.preferences.setTheme("dark"); signal.delete()
        val snapshot = app.backups.capture()
        BackupArchive.write(File(app.filesDir, "dictation-roundtrip.zip"), snapshot, "2026-12-30T00:00:00Z",
            BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)
        expected.writeText(EvoJson.encodeToString(snapshot))
        assertEquals(thirteenTableFixture(), snapshot)
    }
    @Test fun interruptAtStage(): Unit = runBlocking {
        check(stage in setOf("input", "playing", "feedback", "final"))
        ActivityScenario.launch(MainActivity::class.java).use {
            val speech = withContext(Dispatchers.Main) { AndroidOfflinePronunciation(app).also { it.foreground(true) } }
            try {
                val voice = withContext(Dispatchers.Main) {
                    val choice = speech.discover().voices.first { it.engine == "com.reecedunn.espeak" && it.locale == "en-GB" }
                    speech.select(choice)
                }
                // Long enough for the host to observe Started and kill the client,
                // bounded so an engine retaining a dead client's audio cannot occupy
                // its queue throughout the next independent checkpoint scenario.
                val words = if (stage == "playing") listOf("Long running offline dictation speech. ".repeat(5))
                    else if (stage == "feedback") listOf("process example", "second example") else listOf("process example")
                val entries = words.map { app.vocabulary.collect(dictationVocabulary(it), app.database.operations.generation.value) }
                var draft = app.dictation.create(entries, voice, null, app.database.operations.generation.value).input("saved process input 😀")
                app.dictation.save(draft, app.database.operations.generation.value)
                if (stage != "input") {
                    withContext(Dispatchers.Main) { speech.play(stage, draft.items[0].word) }
                    if (stage == "playing") withTimeout(30_000) { speech.events.first { it is PronunciationEvent.Started } }
                    else {
                        val event = withTimeout(30_000) { speech.events.first { it is PronunciationEvent.Completed || it is PronunciationEvent.Failed } }
                        check(event is PronunciationEvent.Completed)
                        draft = draft.heard(event.voice)
                        app.dictation.save(draft, app.database.operations.generation.value)
                        app.dictation.submit(draft, false, app.database.operations.generation.value)
                    }
                }
                expected.writeText(EvoJson.encodeToString(app.backups.capture()))
                signal.writeText(stage)
                delay(120_000)
                fail("Runner must terminate the process at the observed checkpoint")
            } finally { withContext(Dispatchers.Main) { speech.close() } }
        }
    }
    @Test fun verifyRestart() = runBlocking {
        assertEquals(stage, signal.readText())
        val snapshot = EvoJson.decodeFromString<BackupSnapshot>(expected.readText())
        assertEquals(snapshot, app.backups.capture())
        assertEquals("dark", app.preferences.theme.first())
        assertTrue(app.database.dictationDao().drafts().size >= 2)
        assertTrue(app.database.dictationDao().attempts().isNotEmpty())
        snapshot.dictationDrafts.forEach { row -> assertEquals(EvoJson.decodeFromString<DictationDraft>(row.draftJson), app.dictation.load(row.id)) }
        assertEquals(snapshot, app.backups.capture())
    }
}
