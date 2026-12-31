package org.ielts.evo.android

import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.VocabularyViewModel
import org.junit.Assert.*
import org.junit.Test

/** The host kills the real foreground session; interruption is never a JUnit pass. */
class StatisticsProcessTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val stage get() = requireNotNull(InstrumentationRegistry.getArguments().getString("statisticsStage"))
    private val expected get() = File(app.filesDir, "statistics-process-expected.json")
    private val signal get() = File(app.filesDir, "statistics-test-ready")
    @Test fun seed() = runBlocking {
        app.database.openHelper.writableDatabase.execSQL("DROP TRIGGER IF EXISTS fail_viewing_checkpoint")
        app.database.clearAllTables(); seedBackupFixture(app.database, fourteenTableFixture())
        app.preferences.setTheme("dark"); signal.delete()
        val source = app.backups.capture()
        BackupArchive.write(File(app.filesDir, "statistics-roundtrip.zip"), source, "2026-12-31T00:00:00Z", BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)
        assertEquals(fourteenTableFixture(), source)
    }
    @Test fun interruptAtStage(): Unit = runBlocking {
        require(stage in setOf("viewing", "failed"))
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val entry = app.database.vocabularyDao().backup().single().model()
            lateinit var model: VocabularyViewModel
            scenario.onActivity { activity -> model = ViewModelProvider(activity)[VocabularyViewModel::class.java]; model.detail(entry) }
            val originalIds = fourteenTableFixture().vocabularyStudy.map { it.id }.toSet()
            withTimeout(30_000) { while (app.database.vocabularyStudyDao().records().none { it.id !in originalIds && it.durationMs >= 4000 }) delay(50) }
            if (stage == "failed") {
                app.database.openHelper.writableDatabase.execSQL("CREATE TRIGGER fail_viewing_checkpoint BEFORE UPDATE ON vocabulary_study BEGIN SELECT RAISE(ABORT, 'injected'); END")
                delay(700)
                withContext(Dispatchers.Main) { assertTrue(runCatching { model.prepareDataOperation() }.isFailure) }
                withTimeout(10_000) { model.state.first { it.timingError != null } }
            }
            expected.writeText(EvoJson.encodeToString(app.backups.capture()))
            signal.writeText(stage)
            delay(120_000); fail("Host must terminate the process at the observed checkpoint")
        }
    }
    @Test fun verifyRestart() = runBlocking {
        assertEquals(stage, signal.readText())
        val source = EvoJson.decodeFromString<BackupSnapshot>(expected.readText())
        assertEquals(source, app.backups.capture()); assertEquals("dark", app.preferences.theme.first())
        val facts = app.statistics.facts.first()
        val at = Instant.parse("2026-12-31T12:00:00Z")
        val result = LearningStatisticsCalculator.calculate(facts, StatisticsRange.ALL, at, ZoneId.of("UTC"))
        assertEquals(source.vocabularyStudy.sumOf { it.durationMs }, result.vocabularyDurationMs)
        assertEquals(source.vocabularyStudy.size, result.vocabularyViews)
        assertEquals(source, app.backups.capture())
    }
}
