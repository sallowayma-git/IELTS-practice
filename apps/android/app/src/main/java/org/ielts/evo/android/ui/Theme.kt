package org.ielts.evo.android.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalView
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.ui.graphics.Color

private val Light = lightColorScheme(
    primary = Color(0xFF315D50), onPrimary = Color.White,
    primaryContainer = Color(0xFFDCE9DF), onPrimaryContainer = Color(0xFF16382D),
    secondary = Color(0xFF776347), secondaryContainer = Color(0xFFF0E4CC),
    background = Color(0xFFF8F6F0), onBackground = Color(0xFF252D29),
    surface = Color(0xFFFFFDF7), onSurface = Color(0xFF252D29),
    surfaceVariant = Color(0xFFEAECE4), onSurfaceVariant = Color(0xFF5F6861),
    outline = Color(0xFF7F8981), outlineVariant = Color(0xFFD8DDD5),
)
private val Dark = darkColorScheme(
    primary = Color(0xFFA7D0B8), onPrimary = Color(0xFF12372A),
    primaryContainer = Color(0xFF2D4B3D), onPrimaryContainer = Color(0xFFD5EAD9),
    secondary = Color(0xFFDCC59F), secondaryContainer = Color(0xFF53452F),
    background = Color(0xFF141B17), onBackground = Color(0xFFE3E8DF),
    surface = Color(0xFF1C241E), onSurface = Color(0xFFE3E8DF),
    surfaceVariant = Color(0xFF303B32), onSurfaceVariant = Color(0xFFBBC7BC),
    outline = Color(0xFF87958A), outlineVariant = Color(0xFF3D4A40),
)

@Composable
fun EvoTheme(preference: String, content: @Composable () -> Unit) {
    val dark = when (preference) { "dark" -> true; "light" -> false; else -> isSystemInDarkTheme() }
    val view = LocalView.current
    LaunchedEffect(dark, view) {
        (view.context as? ComponentActivity)?.let { activity ->
            val bars = SystemBarStyle.auto(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT) { dark }
            activity.enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        }
    }
    MaterialTheme(colorScheme = if (dark) Dark else Light, content = content)
}
