package org.ielts.evo.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.ViewModelProvider
import org.ielts.evo.android.ui.EvoApp
import org.ielts.evo.android.ui.EvoViewModel
import org.ielts.evo.android.ui.AnnotationViewModel
import org.ielts.evo.android.ui.BackupViewModel
import org.ielts.evo.android.ui.RestoreViewModel
import org.ielts.evo.android.ui.MistakeReviewViewModel
import org.ielts.evo.android.ui.VocabularyViewModel
import org.ielts.evo.android.ui.DictationViewModel
import org.ielts.evo.android.ui.StatisticsViewModel
import org.ielts.evo.android.data.AndroidOfflinePronunciation

class MainActivity : ComponentActivity() {
    private lateinit var model: EvoViewModel
    private lateinit var mistakes: MistakeReviewViewModel
    private lateinit var dictation: DictationViewModel
    private lateinit var vocabulary: VocabularyViewModel
    private lateinit var statistics: StatisticsViewModel
    private val timeChanges = object : android.content.BroadcastReceiver() {
        override fun onReceive(context: android.content.Context?, intent: android.content.Intent?) { statistics.refresh() }
    }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as EvoApplication
        model = ViewModelProvider(this, EvoViewModel.Factory(app.repository, app.preferences, app.sets))[EvoViewModel::class.java]
        mistakes = ViewModelProvider(this, MistakeReviewViewModel.Factory(app.mistakes, app.database.operations))[MistakeReviewViewModel::class.java]
        val annotations = ViewModelProvider(this, AnnotationViewModel.Factory(app.annotations))[AnnotationViewModel::class.java]
        dictation = ViewModelProvider(this, DictationViewModel.Factory(app.dictation, app.vocabulary, { AndroidOfflinePronunciation(app) }, app.database.operations))[DictationViewModel::class.java]
        val readingModel = model; val mistakeModel = mistakes; val dictationModel = dictation
        vocabulary = ViewModelProvider(this, VocabularyViewModel.Factory(app.dictionary, app.vocabulary, app.database.operations,
            app.vocabularyStudy) { covered -> readingModel.obscured(covered); mistakeModel.obscured(covered); dictationModel.obscured(covered) })[VocabularyViewModel::class.java]
        val vocabularyModel = vocabulary
        statistics = ViewModelProvider(this, StatisticsViewModel.Factory(app.statistics, app.database.operations,
            vocabularyModel::clearLookupTiming))[StatisticsViewModel::class.java]
        val backups = ViewModelProvider(this, BackupViewModel.Factory(app.backups, app.backupExporter, app.database.operations,
            vocabularyModel::prepareDataOperation))[BackupViewModel::class.java]
        val restores = ViewModelProvider(this, RestoreViewModel.Factory(app.restoreRepository, app.backupImporter,
            app.restoreJournal, app.database.operations, { vocabularyModel.prepareDataOperation(); model.prepareRestore(); mistakes.prepareRestore(); dictation.prepareRestore() },
            { model.restored(); mistakes.restored(); annotations.restored(); vocabulary.restored(); dictation.restored() }))[RestoreViewModel::class.java]
        setContent { EvoApp(model, annotations, backups, restores, mistakes, vocabulary, dictation, statistics) }
        registerReceiver(timeChanges, android.content.IntentFilter().apply {
            addAction(android.content.Intent.ACTION_TIMEZONE_CHANGED); addAction(android.content.Intent.ACTION_TIME_CHANGED); addAction(android.content.Intent.ACTION_DATE_CHANGED)
        })
    }
    override fun onResume() { super.onResume(); model.foreground(true); mistakes.foreground(true); dictation.foreground(true); vocabulary.foreground(true); statistics.refresh() }
    override fun onPause() { vocabulary.foreground(false); model.foreground(false); mistakes.foreground(false); dictation.foreground(false); super.onPause() }
    override fun onDestroy() { unregisterReceiver(timeChanges); super.onDestroy() }
}
