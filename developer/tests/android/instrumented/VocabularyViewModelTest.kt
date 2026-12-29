package org.ielts.evo.android

import androidx.lifecycle.ViewModelStore
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class VocabularyViewModelTest {
    private class Dictionary : DictionaryRepository {
        override val state = MutableStateFlow(DictionaryResourceState.UNAVAILABLE)
        override suspend fun initialize() = false
        override suspend fun lookup(query: String) = DictionaryLookup(query, available = false)
    }
    private class Repository : VocabularyRepository {
        override val entries = MutableStateFlow(emptyList<VocabularyEntry>())
        var fail = false; var calls = 0; var gate: CompletableDeferred<Unit>? = null
        var conflict: VocabularyEntry? = null
        override suspend fun get(id: String) = entries.value.single { it.id == id }
        override suspend fun collect(entry: VocabularyEntry, generation: Long): VocabularyEntry {
            calls++; gate?.await(); if (fail) error("Injected failure")
            entries.value += entry; return entry
        }
        override suspend fun update(original: VocabularyEntry, word: String, meaning: String, note: String, generation: Long): VocabularyEntry {
            conflict?.let { throw DuplicateVocabulary(it) }; if (fail) error("Injected failure")
            return original.copy(word = word, meaning = meaning, note = note, revision = original.revision + 1).also { next ->
                entries.value = entries.value.map { if (it.id == original.id) next else it }
            }
        }
        override suspend fun delete(original: VocabularyEntry, generation: Long) {
            if (fail) error("Injected failure"); entries.value = entries.value.filterNot { it.id == original.id }
        }
    }
    @Test fun failedWritesAndRepeatedClicksKeepInputsAndCountsUntilCommit() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler)); val store = ViewModelStore()
        try {
            val repo = Repository(); val model = VocabularyViewModel(Dictionary(), repo, LearningDataCoordinator()).also { store.put("v", it) }
            runCurrent(); model.lookup(); model.query("custom"); advanceUntilIdle()
            assertFalse(model.state.value.result!!.available)
            model.collect(null); model.meaning("meaning"); model.note("retained")
            repo.fail = true; model.save(); runCurrent()
            assertEquals("retained", model.state.value.editor!!.note); assertTrue(model.state.value.entries.isEmpty())
            repo.fail = false; repo.gate = CompletableDeferred(); model.save(); runCurrent(); model.save(); runCurrent()
            assertEquals(2, repo.calls); assertTrue(model.state.value.busy)
            repo.gate!!.complete(Unit); runCurrent(); assertEquals(1, model.state.value.entries.size)
            model.requestDelete(); model.cancelDelete(); assertEquals(1, repo.entries.value.size)
            model.requestDelete(); repo.fail = true; model.delete(); runCurrent()
            assertNotNull(model.state.value.deleting); assertEquals(1, model.state.value.entries.size)
            repo.fail = false; model.delete(); runCurrent(); assertTrue(model.state.value.entries.isEmpty())
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
    @Test fun duplicateEditAndDiscardPreserveInputAndRestoreClosesOldEditors() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler)); val store = ViewModelStore()
        try {
            val repo = Repository(); val operations = LearningDataCoordinator()
            val model = VocabularyViewModel(Dictionary(), repo, operations).also { store.put("v", it) }
            runCurrent(); model.lookup(); model.query("word"); advanceUntilIdle(); model.collect(null); model.meaning("meaning"); model.save(); runCurrent()
            val original = model.state.value.detail!!
            model.edit(); model.meaning("duplicate"); repo.conflict = original.copy(id = "existing")
            model.save(); runCurrent(); assertEquals("duplicate", model.state.value.editor!!.meaning)
            model.showDuplicate(true); model.showDuplicate(false); assertEquals("duplicate", model.state.value.editor!!.meaning)
            model.close(); assertTrue(model.state.value.discard); model.keepEditing(); assertNotNull(model.state.value.editor)
            operations.replace { }; runCurrent()
            assertNull(model.state.value.editor); assertNull(model.state.value.detail); assertFalse(model.state.value.busy)
            model.save(); runCurrent(); assertEquals(1, repo.calls)
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
}
