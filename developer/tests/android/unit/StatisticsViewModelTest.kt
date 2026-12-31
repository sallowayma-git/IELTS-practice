package org.ielts.evo.android

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelStore
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class StatisticsViewModelTest {
    private class Repository : LearningStatisticsRepository {
        val source = MutableStateFlow(StatisticsFacts())
        var fail = false
        override val facts get() = flow { check(!fail); emitAll(source) }
    }
    @Test fun failedReadIsNotEmptyAndRetryRestoreAndRangePreserveUserState() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler)); val store = ViewModelStore()
        try {
            val repo = Repository(); repo.fail = true
            val saved = SavedStateHandle(); val operations = LearningDataCoordinator()
            val model = StatisticsViewModel(repo, operations, saved, {}).also { store.put("statistics", it) }
            runCurrent(); assertNotNull(model.state.value.error); assertNull(model.state.value.statistics)
            model.tab(true); model.range(StatisticsRange.THIRTY_DAYS); repo.fail = false; model.reload(); runCurrent()
            assertEquals(0, model.state.value.statistics!!.reading.count)
            assertTrue(model.state.value.history); assertEquals("THIRTY_DAYS", saved.get<String>("range"))
            operations.replace { repo.source.value = StatisticsFacts(vocabulary = listOf(StatisticsCollection("one", Instant.now().toString()))) }
            runCurrent(); assertEquals(1, model.state.value.statistics!!.vocabularyCount)
            assertTrue(model.state.value.history); assertFalse(model.state.value.loading)
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
    @Test fun dateZoneAndForegroundRefreshRecalculateWithoutDatabaseMutation() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler)); val store = ViewModelStore()
        try {
            val repo = Repository(); repo.source.value = StatisticsFacts(attempts = listOf(StatisticsAttempt("review", "one", "2026-12-25T00:00:00Z", 1.0, 1.0, 1234)))
            var time = Instant.parse("2026-12-31T12:00:00Z"); var zone = ZoneId.of("UTC")
            val model = StatisticsViewModel(repo, LearningDataCoordinator(), SavedStateHandle(), {}, { time }, { zone }).also { store.put("statistics", it) }
            model.range(StatisticsRange.SEVEN_DAYS); runCurrent(); assertEquals(1, model.state.value.statistics!!.review.count)
            zone = ZoneId.of("America/Los_Angeles"); model.refresh(); assertEquals(0, model.state.value.statistics!!.review.count)
            zone = ZoneId.of("UTC"); time = time.plusSeconds(86400); advanceTimeBy(1000); runCurrent()
            assertEquals("2027-01-01", model.state.value.statistics!!.lastDate.toString()); assertEquals(0, model.state.value.statistics!!.review.count)
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
}
