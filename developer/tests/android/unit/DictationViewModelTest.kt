package org.ielts.evo.android

import androidx.lifecycle.ViewModelStore
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class DictationViewModelTest {
    private val voice = DictationVoice("offline", "Offline", "1", "en-GB", "en-GB")
    private val time = "2026-12-30T00:00:00Z"
    private fun entry(word: String) = VocabularyEntry(UUID.randomUUID().toString(), word, "meaning $word", "", createdAt = time, updatedAt = time)
    private inner class Speech : OfflinePronunciation {
        val stream = MutableSharedFlow<PronunciationEvent>(extraBufferCapacity = 16)
        override val events = stream.asSharedFlow()
        var catalog = PronunciationCatalog(listOf(voice), voice)
        var selected: DictationVoice? = null
        var request: String? = null
        var fail = false
        var initializationTimeout = false
        var stops = 0
        override suspend fun discover() = catalog
        override suspend fun select(voice: DictationVoice): DictationVoice {
            if (initializationTimeout) withTimeout(1000) { delay(2000) }
            check(!fail); return voice.also { selected = it }
        }
        override suspend fun play(request: String, text: String) { check(!fail); this.request = request }
        override fun foreground(value: Boolean) {}
        override fun stop() { stops++ }
        override fun close() {}
        fun done(id: String = requireNotNull(request)) { stream.tryEmit(PronunciationEvent.Completed(id, voice, 1000, 500)) }
    }
    private inner class Memory : DictationRepository {
        override val drafts = MutableStateFlow<List<DictationDraft>>(emptyList())
        override val attempts = MutableStateFlow<List<DictationAttempt>>(emptyList())
        var saveFailure = false
        var submitFailure = false
        var changedSelection = false
        override suspend fun create(selected: List<VocabularyEntry>, voice: DictationVoice, count: Int?, generation: Long): DictationDraft {
            if (changedSelection) throw ChangedDictationSelection()
            val items = DictationSelection.items(selected, count)
            return DictationDraft(UUID.randomUUID().toString(), items, items.map { DictationProgress() }, voice, time, time).also { drafts.value += it }
        }
        override suspend fun load(id: String) = drafts.value.single { it.id == id }
        override suspend fun save(draft: DictationDraft, generation: Long) {
            check(!saveFailure); draft.validate()
            drafts.value = drafts.value.map { if (it.id == draft.id) draft else it }
        }
        override suspend fun submit(draft: DictationDraft, unknown: Boolean, generation: Long): DictationSubmission {
            check(!submitFailure)
            val answered = draft.answered(unknown)
            return if (answered.complete) {
                val attempt = DictationAttempt(answered.id, answered.updatedAt, answered)
                attempts.value += attempt; drafts.value = drafts.value.filterNot { it.id == draft.id }; DictationSubmission(attempt = attempt)
            } else { save(answered, generation); DictationSubmission(draft = answered) }
        }
        override suspend fun deleteDraft(original: DictationDraft, generation: Long) { drafts.value = drafts.value.filterNot { it.id == original.id } }
        override suspend fun deleteAttempt(id: String, generation: Long) { attempts.value = attempts.value.filterNot { it.id == id } }
    }
    private class Vocabulary(override val entries: MutableStateFlow<List<VocabularyEntry>>) : VocabularyRepository {
        override suspend fun get(id: String) = entries.value.first { it.id == id }
        override suspend fun collect(entry: VocabularyEntry, generation: Long): VocabularyEntry = error("Unused")
        override suspend fun update(original: VocabularyEntry, word: String, meaning: String, note: String, generation: Long): VocabularyEntry = error("Unused")
        override suspend fun delete(original: VocabularyEntry, generation: Long) = Unit
    }
    private inner class Harness(val scheduler: TestCoroutineScheduler) {
        val repository = Memory(); val speech = Speech(); val operations = LearningDataCoordinator()
        val vocabulary = Vocabulary(MutableStateFlow(listOf(entry("hidden-answer"), entry("second-word"))))
        val model = DictationViewModel(repository, vocabulary, speech, operations) { scheduler.currentTime }
        val store = ViewModelStore().also { it.put("dictation", model) }
        fun begin() {
            model.foreground(true); model.visible(true); model.tab(true); scheduler.runCurrent()
            model.newRound(); scheduler.runCurrent(); model.selectFiltered(); model.start(); scheduler.runCurrent()
        }
    }
    private fun exercise(block: suspend TestScope.(Harness) -> Unit) = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val harness = Harness(testScheduler)
        try { runCurrent(); block(harness) } finally { harness.store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
    @Test fun requiresCompletedPlaybackAndShowsFeedbackOnlyAfterSuccessfulCommit() = exercise { h ->
        h.begin(); val model = h.model
        model.input("typed"); runCurrent(); model.submit(false); runCurrent()
        assertFalse(model.state.value.draft!!.feedback)
        model.play(); runCurrent(); h.speech.done(); runCurrent()
        assertEquals(1, model.state.value.draft!!.current.plays)
        h.repository.submitFailure = true; model.submit(false); runCurrent()
        assertFalse(model.state.value.draft!!.feedback); assertEquals("typed", model.state.value.draft!!.current.input)
        h.repository.submitFailure = false; model.submit(false); runCurrent()
        assertTrue(model.state.value.draft!!.feedback)
        val committed = model.state.value.draft!!; model.input("rewrite"); runCurrent(); assertEquals(committed, model.state.value.draft)
        model.next(); runCurrent(); assertEquals(1, model.state.value.draft!!.index)
        model.play(); runCurrent(); h.speech.done(); runCurrent(); model.submit(true); runCurrent()
        assertEquals(DictationScreen.RESULT, model.state.value.screen); assertEquals(1, h.repository.attempts.value.size)
        assertTrue(h.repository.drafts.value.isEmpty())
    }
    @Test fun failedSaveBlocksLeavingAndRetryPreservesInput() = exercise { h ->
        h.begin(); h.repository.saveFailure = true
        h.model.input("retained"); runCurrent(); var left = false
        h.model.leave { left = true }; runCurrent()
        assertFalse(left); assertEquals("retained", h.model.state.value.draft!!.current.input); assertNotNull(h.model.state.value.saveError)
        h.repository.saveFailure = false; h.model.retrySave(); runCurrent(); h.model.leave { left = true }; runCurrent()
        assertTrue(left); assertEquals("retained", h.repository.drafts.value.single().current.input)
    }
    @Test fun backgroundAndRestoreDiscardLateCallbacksWithoutAdvancingAQuestion() = exercise { h ->
        h.begin(); h.model.play(); runCurrent(); val old = h.speech.request!!
        h.model.input("kept"); h.model.foreground(false); runCurrent(); h.speech.done(old); runCurrent()
        assertEquals(0, h.model.state.value.draft!!.current.plays); assertEquals("kept", h.model.state.value.draft!!.current.input)
        h.model.foreground(true); h.model.play(); runCurrent(); val restoreOld = h.speech.request!!
        h.operations.replace {}; runCurrent(); h.speech.done(restoreOld); runCurrent()
        assertNull(h.model.state.value.draft); assertNull(h.model.state.value.pending)
        assertEquals(0, h.repository.drafts.value.single().current.plays)
    }
    @Test fun roundsKeepIndependentInputAndOldPlaybackCannotAffectNextRound() = exercise { h ->
        h.begin(); val first = h.model.state.value.draft!!.id
        h.model.input("first"); h.model.play(); runCurrent(); val old = h.speech.request!!
        h.model.newRound(); runCurrent(); h.model.selectFiltered(); h.model.start(); runCurrent()
        val second = h.model.state.value.draft!!.id
        h.speech.done(old); runCurrent(); assertEquals(0, h.model.state.value.draft!!.current.plays)
        h.model.input("second"); runCurrent(); h.model.open(first); runCurrent()
        assertEquals("first", h.model.state.value.draft!!.current.input)
        assertEquals("second", h.repository.load(second).current.input)
    }
    @Test fun timingExcludesBackgroundPauseAndFeedback() = exercise { h ->
        h.begin(); advanceTimeBy(2000); runCurrent(); h.model.foreground(false); runCurrent()
        advanceTimeBy(10_000); h.model.foreground(true); h.model.pause(); runCurrent()
        advanceTimeBy(10_000); h.model.pause(); runCurrent(); advanceTimeBy(1000)
        h.model.play(); runCurrent(); h.speech.done(); runCurrent(); h.model.submit(true); runCurrent()
        assertEquals(3000L, h.model.state.value.draft!!.durationMs)
        advanceTimeBy(20_000); h.model.next(); runCurrent()
        assertEquals(3000L, h.model.state.value.draft!!.durationMs)
    }
    @Test fun emptyCatalogFailureAndChangedSelectionRemainRecoverable() = exercise { h ->
        h.speech.catalog = PronunciationCatalog(emptyList(), null, 1)
        h.model.newRound(); runCurrent(); assertNull(h.model.state.value.voice)
        h.speech.catalog = PronunciationCatalog(listOf(voice), voice); h.model.detect(); runCurrent()
        h.model.selectFiltered(); h.repository.changedSelection = true
        h.vocabulary.entries.value = h.vocabulary.entries.value.take(1); runCurrent()
        h.model.start(); runCurrent(); assertEquals(1, h.model.state.value.selected.size); assertNotNull(h.model.state.value.error)
        h.repository.changedSelection = false; h.model.start(); runCurrent()
        assertNotNull(h.model.state.value.draft)
    }
    @Test fun onlyOfflineInstalledEnglishVoicesAreEligibleAndDefaultsAreStable() {
        assertFalse(OfflineVoicePolicy.eligible("en", true, emptySet()))
        assertFalse(OfflineVoicePolicy.eligible("en", false, setOf("notInstalled")))
        assertFalse(OfflineVoicePolicy.eligible("fr", false, emptySet()))
        assertTrue(OfflineVoicePolicy.eligible("en", false, emptySet()))
        val us = voice.copy(name = "us", locale = "en-US"); val other = voice.copy(name = "au", locale = "en-AU")
        assertEquals(us, OfflineVoicePolicy.preferred(listOf(other, us, voice), "offline", "us"))
        assertEquals(voice, OfflineVoicePolicy.preferred(listOf(other, us, voice), null, null))
        assertEquals(us, OfflineVoicePolicy.preferred(listOf(other, us), null, null))
    }
    @Test fun initializationTimeoutAndPlaybackFailureKeepInputAndAllowExplicitRetry() = exercise { h ->
        h.begin(); h.model.input("retained during failure"); runCurrent()
        h.speech.initializationTimeout = true; h.model.play(); runCurrent(); advanceTimeBy(1001); runCurrent()
        assertTrue(h.model.state.value.error!!.contains("超时")); assertNull(h.model.state.value.pending)
        h.speech.initializationTimeout = false; h.speech.fail = true; h.model.play(); runCurrent()
        assertNotNull(h.model.state.value.error); assertEquals(0, h.model.state.value.draft!!.current.plays)
        assertEquals("retained during failure", h.model.state.value.draft!!.current.input)
        h.speech.fail = false; h.model.play(); runCurrent(); h.speech.done(); runCurrent()
        assertEquals(1, h.model.state.value.draft!!.current.plays); assertNull(h.model.state.value.error)
    }
    @Test fun failedAndSupersededUtterancesNeverUnlockSubmission() = exercise { h ->
        h.begin(); h.model.play(); runCurrent(); val failed = h.speech.request!!
        h.speech.stream.tryEmit(PronunciationEvent.Failed(failed, "injected synthesis failure")); runCurrent()
        assertNull(h.model.state.value.pending); assertEquals(0, h.model.state.value.draft!!.current.plays)
        h.model.submit(false); runCurrent(); assertFalse(h.model.state.value.draft!!.feedback)
        h.model.play(); runCurrent(); val current = h.speech.request!!
        assertNotEquals(failed, current); h.speech.done(failed); runCurrent()
        assertEquals(0, h.model.state.value.draft!!.current.plays)
        h.speech.done(current); runCurrent(); assertEquals(1, h.model.state.value.draft!!.current.plays)
        h.speech.stream.tryEmit(PronunciationEvent.Failed(failed, "late failure")); runCurrent()
        assertNull(h.model.state.value.error)
    }
}
