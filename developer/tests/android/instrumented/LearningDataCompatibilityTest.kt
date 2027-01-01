package org.ielts.evo.android

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelStore
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.io.IOException
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

/** Every table differs, including raw JSON spelling and retained immutable snapshots.
 * Semantic IDs and references stay valid; the two complete states cannot hide a
 * partially replaced table behind an equal fixture. */
internal fun learningDataBefore() = fourteenTableFixture().let { source -> source.copy(
    drafts = source.drafts.map { it.copy(draftJson = it.draftJson + "\n") },
    attempts = source.attempts.map { it.copy(attemptJson = it.attemptJson + "\n") },
    annotationVersions = source.annotationVersions.map { it.copy(assetJson = it.assetJson + "\n") },
    annotations = source.annotations.map { it.copy(note = "Independent receiver annotation", revision = it.revision + 1) },
    setDrafts = source.setDrafts.map { it.copy(draftJson = it.draftJson + "\n") },
    setAttempts = source.setAttempts.map { it.copy(attemptJson = it.attemptJson + "\n") },
    mistakeSources = source.mistakeSources.map { it.copy(snapshotJson = it.snapshotJson + "\n") },
    mistakes = source.mistakes.map { it.copy(entryJson = it.entryJson + "\n") },
    reviewDrafts = source.reviewDrafts.map { it.copy(draftJson = it.draftJson + "\n") },
    reviewAttempts = source.reviewAttempts.map { it.copy(attemptJson = it.attemptJson + "\n") },
    vocabulary = source.vocabulary.map { it.copy(entryJson = it.entryJson + "\n") },
    dictationDrafts = source.dictationDrafts.map { it.copy(draftJson = it.draftJson + "\n") },
    dictationAttempts = source.dictationAttempts.map { it.copy(attemptJson = it.attemptJson + "\n") },
    vocabularyStudy = source.vocabularyStudy.map { it.copy(durationMs = it.durationMs + 100, revision = it.revision + 1) },
) }.also { it.validate() }

@Serializable
internal data class LearningDataCheckEvidence(
    val scenario: String, val terminalPhase: String,
    val preview: BackupCounts? = null, val local: BackupCounts? = null,
    val formatVersion: Int? = null, val databaseVersion: Int? = null,
    val generationBefore: Long, val generationAfter: Long,
    val staleWriteRejected: Boolean = false,
)

/** Three separately launched instrumentation processes per scenario. Host-side
 * SQLite and archive verification supplies an independent all-column oracle. */
class LearningDataCompatibilityTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val scenario get() = requireNotNull(InstrumentationRegistry.getArguments().getString("learningScenario"))
    private val directory get() = File(app.filesDir, "learning-data-evidence").apply { mkdirs() }
    private val archive get() = File(directory, "target.zip")
    private val staging get() = File(app.cacheDir, "learning-restore-staging")
    private fun staleState() = learningDataBefore().let { before -> before.copy(
        vocabularyStudy = before.vocabularyStudy.map { it.copy(durationMs = it.durationMs + 1, revision = it.revision + 1) }) }
    private fun expected() = when (scenario) {
        "restore", "late-writes" -> fourteenTableFixture()
        "empty" -> BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
        "stale" -> staleState()
        else -> learningDataBefore()
    }
    @Test fun seed() = runBlocking {
        app.database.clearAllTables()
        seedBackupFixture(app.database, fourteenTableFixture())
        app.preferences.setTheme("light")
        BackupArchive.write(archive, app.backups.capture(), "2027-01-01T12:00:00Z",
            BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)
        app.restoreRepository.replace(learningDataBefore(), app.backups.capture().fingerprint())
        app.preferences.setTheme("dark")
        app.restoreJournal.clear(); app.backupImporter.initialize()
        File(directory, "result.json").delete(); File(directory, "input.zip").delete(); File(directory, "preview.json").delete()
        assertEquals(learningDataBefore(), app.backups.capture())
    }

    private fun input(): File {
        if (scenario !in setOf("future", "pair", "corrupt", "reference", "empty")) return archive
        val file = File(directory, "input.zip")
        if (scenario == "corrupt") { file.writeBytes(archive.readBytes().copyOf(32)); return file }
        val data = when (scenario) {
            "reference" -> fourteenTableFixture().copy(annotations = fourteenTableFixture().annotations.map { it.copy(versionId = "missing-version") })
            "empty" -> BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
            else -> fourteenTableFixture()
        }
        val payload = EvoJson.encodeToString(data).toByteArray()
        val original = ZipFile(archive).use { zip -> EvoJson.decodeFromString<BackupManifest>(zip.getInputStream(zip.getEntry("manifest.json")).reader().readText()) }
        val manifest = original.copy(formatVersion = if (scenario == "future") 7 else 6,
            databaseVersion = if (scenario == "future") 8 else if (scenario == "pair") 6 else 7,
            counts = data.counts(), payloadSha256 = BackupArchive.sha256(payload))
        ZipOutputStream(file.outputStream()).use { zip ->
            for ((name, bytes) in listOf("manifest.json" to EvoJson.encodeToString(manifest).toByteArray(), "learning-data.json" to payload)) {
                zip.putNextEntry(ZipEntry(name)); zip.write(bytes); zip.closeEntry()
            }
        }
        return file
    }

    @Test fun exercise() = runBlocking {
        assertEquals(learningDataBefore(), app.backups.capture())
        val input = input()
        val importer = FileBackupImporter(staging, BackupSource {
            if (scenario == "provider") throw IOException("Injected provider read failure")
            input.inputStream()
        }, BuildConfig.APPLICATION_ID)
        val store = ViewModelStore()
        val model = withContext(Dispatchers.Main) {
            RestoreViewModel(app.restoreRepository, importer, app.restoreJournal, app.database.operations, SavedStateHandle())
                .also { store.put("learning", it) }
        }
        suspend fun awaitPhase(vararg phases: RestorePhase) = withTimeout(20_000) { model.state.first { it.phase in phases } }
        suspend fun action(block: () -> Unit) = withContext(Dispatchers.Main) { block() }
        var preview: RestorePreview? = null
        val generation = app.database.operations.generation.value
        var staleWriteRejected = false
        try {
            assertEquals(RestorePhase.IDLE, awaitPhase(RestorePhase.IDLE, RestorePhase.FAILED).phase)
            action { model.start(); check(model.claimPicker(requireNotNull(model.state.value.requestId))); model.selected("provider-source") }
            val selected = awaitPhase(RestorePhase.PREVIEW, RestorePhase.FAILED)
            assertEquals(learningDataBefore(), app.backups.capture())
            if (scenario in setOf("future", "pair", "corrupt", "reference", "provider")) {
                assertEquals(RestorePhase.FAILED, selected.phase)
            } else {
                assertEquals(RestorePhase.PREVIEW, selected.phase)
                preview = requireNotNull(selected.preview)
                assertEquals(if (scenario == "empty") expected().counts() else fourteenTableFixture().counts(), preview.targetCounts)
                assertEquals(learningDataBefore().counts(), preview.local.counts)
                File(directory, "preview.json").writeText(EvoJson.encodeToString(app.backups.capture()))
                if (scenario == "cancel") {
                    action { model.requestConfirmation(); model.dismissConfirmation(); model.cancel() }
                    awaitPhase(RestorePhase.IDLE)
                } else {
                    if (scenario == "stale") app.restoreRepository.replace(staleState(), learningDataBefore().fingerprint())
                    if (scenario == "tampered") staging.listFiles().orEmpty().single().appendBytes(byteArrayOf(1))
                    if (scenario == "rollback") app.database.openHelper.writableDatabase.execSQL(
                        "CREATE TRIGGER reject_integrated_restore BEFORE INSERT ON vocabulary_study BEGIN SELECT RAISE(ABORT, 'injected final-table failure'); END")
                    action { model.requestConfirmation(); model.restore() }
                    val result = awaitPhase(RestorePhase.SUCCESS, RestorePhase.FAILED, RestorePhase.PREVIEW)
                    assertEquals(when (scenario) {
                        "stale" -> RestorePhase.PREVIEW
                        "tampered", "rollback" -> RestorePhase.FAILED
                        else -> RestorePhase.SUCCESS
                    }, result.phase)
                    if (scenario == "stale") { action { model.cancel() }; awaitPhase(RestorePhase.IDLE) }
                    if (scenario == "rollback") app.database.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_integrated_restore")
                    if (scenario == "late-writes") {
                        staleWriteRejected = runCatching {
                            app.database.operations.write(generation) { app.database.readingDao().clearDrafts() }
                        }.isFailure
                        assertTrue(staleWriteRejected)
                    }
                }
            }
            assertEquals(expected(), app.backups.capture())
            assertEquals("dark", app.preferences.theme.first())
            assertNull(app.restoreJournal.read())
            assertTrue(staging.listFiles().orEmpty().isEmpty())
            File(directory, "result.json").writeText(EvoJson.encodeToString(LearningDataCheckEvidence(
                scenario, model.state.value.phase.name, preview?.targetCounts, preview?.local?.counts,
                preview?.manifest?.formatVersion, preview?.manifest?.databaseVersion,
                generation, app.database.operations.generation.value, staleWriteRejected)))
        } finally { withContext(Dispatchers.Main) { store.clear() } }
    }

    @Test fun verifyRestart() = runBlocking {
        assertEquals(expected(), app.backups.capture())
        assertEquals("dark", app.preferences.theme.first())
        assertNull(app.restoreJournal.read())
        assertTrue(staging.listFiles().orEmpty().isEmpty())
        assertEquals(scenario, EvoJson.decodeFromString<LearningDataCheckEvidence>(File(directory, "result.json").readText()).scenario)
    }
}
