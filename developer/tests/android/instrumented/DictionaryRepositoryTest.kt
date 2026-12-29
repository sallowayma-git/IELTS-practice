package org.ielts.evo.android

import androidx.test.core.app.ApplicationProvider
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileNotFoundException
import java.util.UUID
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.data.*
import org.junit.Assert.*
import org.junit.Test

class DictionaryRepositoryTest {
    private val app = ApplicationProvider.getApplicationContext<EvoApplication>()
    private fun exercise(block: suspend (File) -> Unit) = runBlocking {
        val directory = File(app.cacheDir, "dictionary-test-${UUID.randomUUID()}").apply { mkdirs() }
        try { block(directory) } finally { directory.deleteRecursively() }
    }
    private fun resource(name: String) = app.assets.open("dictionary/$name")

    @Test fun freshBundledInstallSupportsExactInflectionPrefixAndMissingWordsOffline() = exercise { directory ->
        AssetDictionaryRepository(directory, ::resource).use { repository ->
            assertTrue(repository.initialize())
            assertEquals(DictionaryResourceState.READY, repository.state.value)
            assertEquals("study", repository.lookup("  STUDY  ").exact!!.word)
            assertTrue(repository.lookup("studied").candidates.any { it.key == "study" })
            val prefix = repository.lookup("stud").suggestions
            assertTrue(prefix.size in 1..20)
            assertEquals(prefix.sortedBy { it.key }, prefix)
            assertTrue(prefix.all { it.key.startsWith("stud") })
            assertTrue(repository.lookup("bank").exact!!.senses().any { it.language == "zh" })
            val missing = repository.lookup("zzzz-evo-unmatched-word")
            assertTrue(missing.available); assertNull(missing.exact); assertTrue(missing.candidates.isEmpty())
        }
        assertFalse(File(directory, "install.tmp").exists())
    }

    @Test fun unavailableAndCorruptResourceAreExplicitAndRetryable() = exercise { directory ->
        var mode = 0
        AssetDictionaryRepository(directory) { name ->
            when {
                mode == 0 -> throw FileNotFoundException("injected missing asset")
                mode == 1 && name.endsWith(".pack") -> ByteArrayInputStream("damaged".toByteArray())
                else -> resource(name)
            }
        }.use { repository ->
            assertFalse(repository.lookup("study").available)
            assertEquals(DictionaryResourceState.UNAVAILABLE, repository.state.value)
            mode = 1; assertFalse(repository.initialize())
            assertFalse(File(directory, "install.tmp").exists())
            mode = 2; assertTrue(repository.initialize())
            assertNotNull(repository.lookup("study").exact)
        }
    }

    @Test fun interruptedInstallationAndDamagedPrivateCopyAreRebuiltWithoutLearningWrites() = exercise { directory ->
        File(directory, "install.tmp").writeText("interrupted")
        AssetDictionaryRepository(directory, ::resource).use { assertTrue(it.initialize()) }
        directory.listFiles()!!.single { it.extension == "db" }.writeText("corrupted private resource")
        AssetDictionaryRepository(directory, ::resource).use {
            assertTrue(it.initialize()); assertNotNull(it.lookup("apple").exact)
        }
        assertFalse(File(directory, "install.tmp").exists())
    }
}
