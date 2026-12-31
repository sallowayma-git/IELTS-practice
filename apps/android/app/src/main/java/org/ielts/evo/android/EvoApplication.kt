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
import org.ielts.evo.android.data.RoomBackupRestoreRepository
import org.ielts.evo.android.data.FileBackupImporter
import org.ielts.evo.android.data.BackupSource
import org.ielts.evo.android.data.FileRestoreJournal
import android.net.Uri

class EvoApplication : Application() {
    val database by lazy { EvoDatabase.open(this) }
    val repository by lazy { RoomReadingRepository.create(this, database) }
    val sets by lazy { org.ielts.evo.android.data.RoomReadingSetRepository.create(this, database, repository) }
    val annotations by lazy { RoomAnnotationRepository(database) }
    val mistakes by lazy { org.ielts.evo.android.data.RoomMistakeReviewRepository(database) }
    val dictionary by lazy { org.ielts.evo.android.data.AssetDictionaryRepository(this) }
    val vocabulary by lazy { org.ielts.evo.android.data.RoomVocabularyRepository(database) }
    val statistics by lazy { org.ielts.evo.android.data.RoomLearningStatisticsRepository(database) }
    val vocabularyStudy by lazy { org.ielts.evo.android.data.RoomVocabularyStudyRepository(database) }
    val dictation by lazy { org.ielts.evo.android.data.RoomDictationRepository(database) }
    val preferences by lazy { DisplayPreferences(this) }
    val backups by lazy { RoomBackupRepository(database) }
    val backupExporter by lazy { FileBackupExporter(File(cacheDir, "learning-backup-staging"),
        DocumentBackupDestination(contentResolver), BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE) }
    val restoreRepository by lazy { RoomBackupRestoreRepository(database) }
    val backupImporter by lazy { FileBackupImporter(File(cacheDir, "learning-restore-staging"),
        BackupSource { requireNotNull(contentResolver.openInputStream(Uri.parse(it))) }, BuildConfig.APPLICATION_ID) }
    val restoreJournal by lazy { FileRestoreJournal(File(filesDir, "restore-operation.json")) }
}
