package org.ielts.evo.android

import android.app.Application
import java.io.File
import org.ielts.evo.android.data.RoomBackupRepository
import org.ielts.evo.android.data.FileBackupExporter
import org.ielts.evo.android.data.DocumentBackupDestination
import org.ielts.evo.android.data.DisplayPreferences
import org.ielts.evo.android.data.EvoDatabase
import org.ielts.evo.android.data.RoomReadingRepository
import org.ielts.evo.android.data.RoomAnnotationRepository

class EvoApplication : Application() {
    val database by lazy { EvoDatabase.open(this) }
    val repository by lazy { RoomReadingRepository.create(this, database) }
    val annotations by lazy { RoomAnnotationRepository(database) }
    val preferences by lazy { DisplayPreferences(this) }
    val backups by lazy { RoomBackupRepository(database) }
    val backupExporter by lazy { FileBackupExporter(File(cacheDir, "learning-backup-staging"),
        DocumentBackupDestination(contentResolver), BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE) }
}
