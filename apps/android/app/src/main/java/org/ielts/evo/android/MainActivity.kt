package org.ielts.evo.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.ViewModelProvider
import org.ielts.evo.android.ui.EvoApp
import org.ielts.evo.android.ui.EvoViewModel

class MainActivity : ComponentActivity() {
    private lateinit var model: EvoViewModel
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as EvoApplication
        model = ViewModelProvider(this, EvoViewModel.Factory(app.repository, app.preferences))[EvoViewModel::class.java]
        setContent { EvoApp(model) }
    }
    override fun onStart() { super.onStart(); model.foreground(true) }
    override fun onStop() { model.foreground(false); super.onStop() }
}
