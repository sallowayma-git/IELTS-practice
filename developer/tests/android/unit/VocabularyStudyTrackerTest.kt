package org.ielts.evo.android

import java.time.Instant
import kotlinx.coroutines.*
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class VocabularyStudyTrackerTest {
    private class Store(val operations: LearningDataCoordinator) : VocabularyStudyRepository {
        val rows = linkedMapOf<String, VocabularyStudyRecord>()
        var fail = false
        var gate: CompletableDeferred<Unit>? = null
        override suspend fun begin(record: VocabularyStudyRecord, generation: Long) = operations.write(generation) {
            gate?.await(); check(!fail); rows.putIfAbsent(record.id, record); Unit
        }
        override suspend fun save(record: VocabularyStudyRecord, generation: Long) = operations.write(generation) {
            check(!fail); val old = requireNotNull(rows[record.id]); require(record.durationMs >= old.durationMs)
            rows[record.id] = record
        }
        override suspend fun clearLookup(generation: Long) = operations.write(generation) { check(!fail); rows.entries.removeAll { it.value.kind == "lookup" }; Unit }
    }
    private val word = VocabularyStudyTarget("lookup", lookupKey = "word")
    private val entry = VocabularyStudyTarget("saved", entryId = "8a2586c8-7773-4e8b-ae24-0dfe086938cf")
    private val start = Instant.parse("2026-12-31T00:00:00Z")

    @Test fun interactionPauseRotationAndBackgroundKeepOneIdButReopeningCreatesAnother() = runTest {
        val operations = LearningDataCoordinator(); val store = Store(operations)
        var mono = 0L
        val tracker = VocabularyStudyTracker(store, operations, backgroundScope, { mono }, { start.plusMillis(mono) })
        tracker.select(word, false); runCurrent(); assertTrue(store.rows.isEmpty())
        tracker.select(word, true); runCurrent(); val id = store.rows.keys.single()
        mono = 2100; tracker.select(word, false); runCurrent()
        mono = 9000; tracker.select(word, false); tracker.select(word, true); runCurrent()
        mono = 10200; tracker.select(word, false); runCurrent()
        assertEquals(3300L, store.rows.getValue(id).durationMs); assertEquals(1, store.rows.size)
        tracker.select(null, false); tracker.select(word, true); runCurrent()
        mono = 11000; tracker.select(null, false); runCurrent()
        assertEquals(2, store.rows.size); assertEquals(4100L, store.rows.values.sumOf { it.durationMs })
    }
    @Test fun fiveSecondCheckpointsAndNormalExitSaveOnlyMonotonicTail() = runTest {
        val operations = LearningDataCoordinator(); val store = Store(operations)
        var wall = start
        val tracker = VocabularyStudyTracker(store, operations, backgroundScope, { testScheduler.currentTime }, { wall })
        tracker.select(word, true); runCurrent()
        advanceTimeBy(5000); runCurrent(); assertEquals(5000L, store.rows.values.single().durationMs)
        wall = start.minusSeconds(10000)
        advanceTimeBy(1234); tracker.pauseAndFlush()
        assertEquals(6234L, store.rows.values.single().durationMs)
        assertEquals(start.toString(), store.rows.values.single().updatedAt)
        tracker.flush(); tracker.flush(); assertEquals(6234L, store.rows.values.single().durationMs)
    }
    @Test fun failedSaveRetainsCumulativeValueAcrossSwitchAndExplicitRetryWithoutDoubleCounting() = runTest {
        val operations = LearningDataCoordinator(); val store = Store(operations)
        var mono = 0L
        val tracker = VocabularyStudyTracker(store, operations, backgroundScope, { mono }, { start.plusMillis(mono) })
        tracker.select(word, true); runCurrent()
        mono = 3200; store.fail = true; tracker.select(entry, true); runCurrent()
        assertNotNull(tracker.error.value); assertEquals(0L, store.rows.values.single().durationMs)
        mono = 4400; tracker.select(null, false); runCurrent()
        store.fail = false; assertTrue(tracker.flush()); assertNull(tracker.error.value)
        tracker.flush(); assertEquals(2, store.rows.size); assertEquals(4400L, store.rows.values.sumOf { it.durationMs })
    }
    @Test fun clearOrdersAfterAnInFlightBeginAndDiscardsFailedPendingLookup() = runTest {
        val operations = LearningDataCoordinator(); val store = Store(operations)
        val tracker = VocabularyStudyTracker(store, operations, backgroundScope, { testScheduler.currentTime }, { start })
        store.gate = CompletableDeferred(); tracker.select(word, true); runCurrent()
        val clear = async { tracker.clearLookup() }; runCurrent(); assertFalse(clear.isCompleted)
        store.gate!!.complete(Unit); runCurrent(); clear.await()
        tracker.flush(); assertTrue(store.rows.isEmpty())
        store.fail = true; tracker.select(word, true); runCurrent(); tracker.select(null, false); runCurrent()
        store.fail = false; tracker.clearLookup(); tracker.flush(); assertTrue(store.rows.isEmpty())
    }
    @Test fun deletionAndRestorationInvalidateRetriesWithoutRecreatingRecords() = runTest {
        val operations = LearningDataCoordinator(); val store = Store(operations)
        var mono = 0L
        val tracker = VocabularyStudyTracker(store, operations, backgroundScope, { mono }, { start.plusMillis(mono) })
        tracker.select(entry, true); runCurrent(); mono = 1000; store.fail = true
        tracker.select(null, false); runCurrent()
        tracker.deleteEntry(entry.entryId!!) { store.rows.clear() }; store.fail = false
        tracker.flush(); assertTrue(store.rows.isEmpty())
        tracker.select(word, true); runCurrent(); mono = 2000; store.fail = true
        tracker.select(null, false); runCurrent()
        operations.replace { store.rows.clear() }; store.fail = false
        tracker.flush(); assertTrue(store.rows.isEmpty()); assertNull(tracker.error.value)
    }
    @Test fun normalOwnerDisposalDoesNotCancelAnAlreadyRequestedTailWrite() = runTest {
        val operations = LearningDataCoordinator(); val store = Store(operations)
        val owner = CoroutineScope(SupervisorJob() + StandardTestDispatcher(testScheduler))
        var mono = 0L
        val tracker = VocabularyStudyTracker(store, operations, owner, { mono }, { start.plusMillis(mono) })
        store.gate = CompletableDeferred(); tracker.select(word, true); runCurrent()
        mono = 2345; tracker.select(word, false); owner.cancel()
        store.gate!!.complete(Unit); runCurrent()
        assertEquals(2345L, store.rows.values.single().durationMs)
    }
}
