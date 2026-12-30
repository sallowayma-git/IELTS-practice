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
import org.ielts.evo.android.data.AndroidOfflinePronunciation

class MainActivity : ComponentActivity() {
    private lateinit var model: EvoViewModel
    private lateinit var mistakes: MistakeReviewViewModel
    private lateinit var dictation: DictationViewModel
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as EvoApplication
        model = ViewModelProvider(this, EvoViewModel.Factory(app.repository, app.preferences, app.sets))[EvoViewModel::class.java]
        mistakes = ViewModelProvider(this, MistakeReviewViewModel.Factory(app.mistakes, app.database.operations))[MistakeReviewViewModel::class.java]
        val annotations = ViewModelProvider(this, AnnotationViewModel.Factory(app.annotations))[AnnotationViewModel::class.java]
        val vocabulary = ViewModelProvider(this, VocabularyViewModel.Factory(app.dictionary, app.vocabulary, app.database.operations))[VocabularyViewModel::class.java]
        dictation = ViewModelProvider(this, DictationViewModel.Factory(app.dictation, app.vocabulary, { AndroidOfflinePronunciation(app) }, app.database.operations))[DictationViewModel::class.java]
        val backups = ViewModelProvider(this, BackupViewModel.Factory(app.backups, app.backupExporter, app.database.operations))[BackupViewModel::class.java]
        val restores = ViewModelProvider(this, RestoreViewModel.Factory(app.restoreRepository, app.backupImporter,
            app.restoreJournal, app.database.operations, { model.prepareRestore(); mistakes.prepareRestore(); dictation.prepareRestore() },
            { model.restored(); mistakes.restored(); annotations.restored(); vocabulary.restored(); dictation.restored() }))[RestoreViewModel::class.java]
        setContent { EvoApp(model, annotations, backups, restores, mistakes, vocabulary, dictation) }
    }
    override fun onStart() { super.onStart(); model.foreground(true); mistakes.foreground(true); dictation.foreground(true) }
    override fun onStop() { model.foreground(false); mistakes.foreground(false); dictation.foreground(false); super.onStop() }
}
