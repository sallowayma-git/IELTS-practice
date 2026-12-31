package org.ielts.evo.android.ui

import androidx.lifecycle.*
import androidx.lifecycle.viewmodel.CreationExtras
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

data class StatisticsUiState(val history: Boolean = false, val range: StatisticsRange = StatisticsRange.ALL,
    val statistics: LearningStatistics? = null, val loading: Boolean = true, val error: String? = null,
    val confirmingClear: Boolean = false, val busy: Boolean = false, val clearError: String? = null,
    val operation: Boolean = false)

class StatisticsViewModel(private val repository: LearningStatisticsRepository,
    private val operations: LearningDataCoordinator, private val saved: SavedStateHandle,
    private val clearLookup: suspend () -> Unit, private val now: () -> Instant = Instant::now,
    private val zone: () -> ZoneId = ZoneId::systemDefault) : ViewModel() {
    private val mutable = MutableStateFlow(StatisticsUiState(history = saved["history"] ?: false,
        range = saved.get<String>("range")?.let { runCatching { StatisticsRange.valueOf(it) }.getOrNull() } ?: StatisticsRange.ALL))
    val state = mutable.asStateFlow()
    private var facts: StatisticsFacts? = null
    private var reader: Job? = null
    init {
        reload()
        viewModelScope.launch { operations.generation.drop(1).collect { reload() } }
        viewModelScope.launch { operations.operation.collect { value -> mutable.update { it.copy(operation = value != null) } } }
        viewModelScope.launch { while (true) {
            delay(1000)
            val current = state.value.statistics
            val tz = zone()
            if (current != null && (current.zone != tz.id || current.lastDate != now().atZone(tz).toLocalDate())) refresh()
        } }
    }
    fun tab(history: Boolean) { saved["history"] = history; mutable.update { it.copy(history = history) } }
    fun range(value: StatisticsRange) { saved["range"] = value.name; mutable.update { it.copy(range = value) }; refresh() }
    fun refresh() {
        val input = facts ?: return
        try { mutable.update { it.copy(statistics = LearningStatisticsCalculator.calculate(input, it.range, now(), zone()), loading = false, error = null) } }
        catch (_: Exception) { mutable.update { it.copy(statistics = null, loading = false, error = "统计暂时无法读取，请重试。") } }
    }
    fun reload() {
        reader?.cancel(); facts = null
        mutable.update { it.copy(statistics = null, loading = true, error = null, confirmingClear = false, clearError = null) }
        reader = viewModelScope.launch {
            try { repository.facts.collect { input -> facts = input; refresh() } }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (_: Exception) { facts = null; mutable.update { it.copy(statistics = null, loading = false, error = "统计暂时无法读取，请重试。") } }
        }
    }
    fun requestClear() { if (!state.value.busy && !state.value.operation) mutable.update { it.copy(confirmingClear = true, clearError = null) } }
    fun cancelClear() { if (!state.value.busy) mutable.update { it.copy(confirmingClear = false, clearError = null) } }
    fun clear() {
        if (!state.value.confirmingClear || state.value.busy || operations.operation.value != null) return
        mutable.update { it.copy(busy = true, clearError = null) }
        viewModelScope.launch {
            try { clearLookup(); mutable.update { it.copy(busy = false, confirmingClear = false) } }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (_: Exception) { mutable.update { it.copy(busy = false, clearError = "清除失败，请重试。") } }
        }
    }
    class Factory(private val repository: LearningStatisticsRepository, private val operations: LearningDataCoordinator,
        private val clearLookup: suspend () -> Unit) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST") override fun <T : ViewModel> create(modelClass: Class<T>, extras: CreationExtras): T =
            StatisticsViewModel(repository, operations, extras.createSavedStateHandle(), clearLookup) as T
    }
}
