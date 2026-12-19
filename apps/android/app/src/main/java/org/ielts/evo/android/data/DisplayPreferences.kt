package org.ielts.evo.android.data

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.map
import androidx.datastore.preferences.core.emptyPreferences
import java.io.IOException

private val Context.displayDataStore by preferencesDataStore("display")

class DisplayPreferences(context: Context) {
    private val store = context.displayDataStore
    private val themeKey = stringPreferencesKey("theme")
    val theme = store.data.catch { if (it is IOException) emit(emptyPreferences()) else throw it }
        .map { it[themeKey] ?: "system" }
    suspend fun setTheme(value: String) {
        require(value in setOf("system", "light", "dark"))
        store.edit { it[themeKey] = value }
    }
}
