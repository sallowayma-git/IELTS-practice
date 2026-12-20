package org.ielts.evo.android

import android.app.Application
import org.ielts.evo.android.data.DisplayPreferences
import org.ielts.evo.android.data.EvoDatabase
import org.ielts.evo.android.data.RoomReadingRepository
import org.ielts.evo.android.data.RoomAnnotationRepository

class EvoApplication : Application() {
    val database by lazy { EvoDatabase.open(this) }
    val repository by lazy { RoomReadingRepository.create(this, database) }
    val annotations by lazy { RoomAnnotationRepository(database) }
    val preferences by lazy { DisplayPreferences(this) }
}
