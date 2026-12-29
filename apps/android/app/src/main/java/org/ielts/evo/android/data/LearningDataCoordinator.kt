package org.ielts.evo.android.data

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Shared by all repositories using one database, including queued writes. */
class LearningDataCoordinator {
    private val writes = Mutex()
    private val mutableGeneration = MutableStateFlow(0L)
    val generation = mutableGeneration.asStateFlow()
    private val mutableOperation = MutableStateFlow<String?>(null)
    val operation = mutableOperation.asStateFlow()

    @Synchronized fun claim(name: String): Boolean {
        if (mutableOperation.value != null) return false
        mutableOperation.value = name
        return true
    }
    @Synchronized fun release(name: String) {
        if (mutableOperation.value == name) mutableOperation.value = null
    }

    suspend fun <T> write(expectedGeneration: Long = mutableGeneration.value, block: suspend () -> T): T {
        return writes.withLock {
            check(expectedGeneration == mutableGeneration.value) { "Learning data was restored; reopen the record" }
            block()
        }
    }

    suspend fun <T> replace(block: suspend () -> T): T = writes.withLock {
        block().also { mutableGeneration.value += 1 }
    }
}
