package org.ielts.evo.android

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelStore
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayInputStream
import java.io.File
import java.util.concurrent.CountDownLatch
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

/** Invoked only by the emulator runner. The stage method is deliberately killed,
 * never counted as a passing test; a separate process verifies every column. */
class RestoreProcessTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val stage get() = requireNotNull(InstrumentationRegistry.getArguments().getString("restoreStage"))
    private val signal get() = File(app.filesDir, "restore-test-ready")
    private val learningData get() = InstrumentationRegistry.getArguments().getString("learningDataRestore") == "true"
    private fun fixture() = if (learningData || InstrumentationRegistry.getArguments().getString("statisticsRestore") == "true") fourteenTableFixture() else if (InstrumentationRegistry.getArguments().getString("dictationRestore") == "true") thirteenTableFixture() else elevenTableFixture()
    private fun old() = if (learningData) learningDataBefore() else fixture().let { fixture -> fixture.copy(
        drafts = fixture.drafts.map { it.copy(draftJson = it.draftJson + "\n") },
        attempts = emptyList(),
        annotationVersions = fixture.annotationVersions.map { it.copy(createdAt = "2026-12-24T00:00:00Z") },
        annotations = fixture.annotations.map { it.copy(note = "Before restore", revision = it.revision + 1) },
        vocabulary = fixture.vocabulary.map { row ->
            val value = EvoJson.decodeFromString<VocabularyEntry>(row.entryJson).copy(note = "Before restore", revision = row.revision + 1)
            row.copy(revision = value.revision, entryJson = EvoJson.encodeToString(value))
        },
        dictationDrafts = fixture.dictationDrafts.map { it.copy(draftJson = it.draftJson + "\n") },
        dictationAttempts = emptyList(),
    ) }
    private fun ready() { signal.writeText(stage) }
    @Test fun seed() = runBlocking {
        check(stage in setOf("reading", "transaction", "committed"))
        app.database.clearAllTables()
        seedBackupFixture(app.database, old())
        app.preferences.setTheme("dark")
        app.restoreJournal.clear()
        app.backupImporter.initialize()
        signal.delete()
        assertEquals(old(), app.backups.capture())
    }
    @Test fun interruptAtStage(): Unit = runBlocking {
        val before = old().fingerprint()
        val target = fixture()
        assertEquals(old(), app.backups.capture())
        if (stage == "reading") {
            app.restoreJournal.begin(RestoreOperationRecord("reading-test", before, fingerprintVersion = 6))
            val bytes = restoreTestArchive(target)
            val importer = FileBackupImporter(File(app.cacheDir, "learning-restore-staging"), BackupSource {
                object : ByteArrayInputStream(bytes) {
                    private var first = true
                    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
                        if (first) { first = false; return super.read(buffer, offset, minOf(length, 16)) }
                        ready()
                        check(CountDownLatch(1).await(120, java.util.concurrent.TimeUnit.SECONDS)) { "Runner did not terminate the reading process" }
                        return -1
                    }
                }
            }, BuildConfig.APPLICATION_ID)
            importer.prepare("test-source")
        } else {
            app.restoreJournal.begin(RestoreOperationRecord("process-test", before, target.fingerprint(), fingerprintVersion = 6))
            if (stage == "transaction") {
                app.database.withTransaction {
                    app.restoreRepository.replace(target, before)
                    // This is the real complete replacement, nested inside an
                    // uncommitted Room transaction. Killing the process must undo it.
                    ready()
                    delay(120_000)
                }
            } else {
                check(stage == "committed")
                app.restoreRepository.replace(target, before)
                ready()
                delay(120_000)
            }
        }
        fail("The runner must kill this process at the observed checkpoint")
    }
    @Test fun verifyRestart() = runBlocking {
        val expected = if (stage == "committed") fixture() else old()
        assertEquals(stage, signal.readText())
        assertEquals(expected, app.backups.capture())
        assertEquals("dark", app.preferences.theme.first())
        val store = ViewModelStore()
        val model = withContext(Dispatchers.Main) {
            RestoreViewModel(app.restoreRepository, app.backupImporter, app.restoreJournal,
                app.database.operations, SavedStateHandle()).also { store.put("restore", it) }
        }
        try {
            val result = withTimeout(20_000) { model.state.first { it.phase != RestorePhase.INITIALIZING } }
            assertEquals(RestorePhase.IDLE, result.phase)
            if (stage == "committed") assertTrue(result.message.orEmpty().contains("完整一致"))
            if (stage == "transaction") assertTrue(result.message.orEmpty().contains("未提交"))
            if (stage == "reading") assertTrue(result.message.orEmpty().contains("读取备份已中断"))
            if (learningData) File(app.filesDir, "learning-recovery-message.txt").writeText(requireNotNull(result.message))
            assertNull(app.restoreJournal.read())
            assertTrue(File(app.cacheDir, "learning-restore-staging").listFiles().orEmpty().isEmpty())
            assertEquals(expected, app.backups.capture())
            assertEquals("dark", app.preferences.theme.first())
        } finally { withContext(Dispatchers.Main) { store.clear() } }
    }
}
