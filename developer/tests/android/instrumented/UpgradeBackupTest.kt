package org.ielts.evo.android

import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** Ordered, separate processes driven only by run_upgrade_checks.py. */
class UpgradeBackupTest {
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val archive get() = File(app.filesDir, "upgrade-roundtrip.zip")

    @Test fun exportUpgradedData() = runBlocking {
        val before = app.backups.capture()
        assertTrue(before.drafts.isNotEmpty() && before.attempts.isNotEmpty())
        val prepared = app.backupExporter.prepare(before)
        try {
            prepared.file.copyTo(archive, overwrite = false)
            assertEquals(before.counts(), BackupArchive.verify(archive).counts)
            assertEquals(before, app.backups.capture())
        } finally { app.backupExporter.discard(prepared) }
    }

    @Test fun replaceWithEmpty() = runBlocking {
        check(archive.isFile)
        val empty = BackupSnapshotV1(emptyList(), emptyList(), emptyList(), emptyList())
        app.restoreRepository.replace(empty, app.restoreRepository.current().fingerprint)
        assertEquals(empty, app.backups.capture())
    }

    @Test fun restoreExport() = runBlocking {
        assertEquals(BackupCounts(0, 0, 0, 0), app.backups.capture().counts())
        val imported = app.backupImporter.prepare(Uri.fromFile(archive).toString())
        try {
            app.backupImporter.verify(imported)
            assertEquals(BuildConfig.VERSION_NAME, imported.manifest.versionName)
            assertEquals(BuildConfig.VERSION_CODE, imported.manifest.versionCode)
            app.restoreRepository.replace(imported.snapshot, app.restoreRepository.current().fingerprint)
            assertEquals(imported.snapshot, app.backups.capture())
        } finally { app.backupImporter.discard(imported) }
    }
}
