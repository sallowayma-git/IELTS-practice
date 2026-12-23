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

class MainActivity : ComponentActivity() {
    private lateinit var model: EvoViewModel
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as EvoApplication
        model = ViewModelProvider(this, EvoViewModel.Factory(app.repository, app.preferences))[EvoViewModel::class.java]
        val annotations = ViewModelProvider(this, AnnotationViewModel.Factory(app.annotations))[AnnotationViewModel::class.java]
        val backups = ViewModelProvider(this, BackupViewModel.Factory(app.backups, app.backupExporter))[BackupViewModel::class.java]
        setContent { EvoApp(model, annotations, backups) }
    }
    override fun onStart() { super.onStart(); model.foreground(true) }
    override fun onStop() { model.foreground(false); super.onStop() }
}
