package org.ielts.evo.android.ui

import android.os.SystemClock
import java.time.Instant
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

data class VocabularyStudyTarget(val kind: String, val entryId: String? = null, val lookupKey: String? = null)

/** Main-thread session state; the mutex also orders deletion against pending inserts and retries. */
class VocabularyStudyTracker(private val repository: VocabularyStudyRepository,
    private val operations: LearningDataCoordinator, private val scope: CoroutineScope,
    private val nowMs: () -> Long = SystemClock::elapsedRealtime, private val now: () -> Instant = Instant::now) {
    private data class Pending(val initial: VocabularyStudyRecord, val generation: Long,
        var latest: VocabularyStudyRecord = initial, var inserted: Boolean = false, var savedRevision: Long = -1)
    private val pending = linkedMapOf<String, Pending>()
    private val writes = Mutex()
    private var current: Pending? = null
    private var target: VocabularyStudyTarget? = null
    private var clock = PracticeClock()
    private var running = false
    private var generation = operations.generation.value
    private val mutableError = MutableStateFlow<String?>(null)
    val error = mutableError.asStateFlow()

    init { scope.launch { while (true) { delay(5000); if (running) { checkpoint(); flush() } } } }

    fun select(value: VocabularyStudyTarget?, active: Boolean) {
        if (generation != operations.generation.value) restored()
        if (target != value) {
            clock.setActive(false, nowMs()); checkpoint()
            target = value; current = null; clock = PracticeClock(); running = false
        }
        // Do not create a viewing merely because a hidden detail exists in state.
        if (value != null && active && current == null) {
            val at = now().toString()
            val record = VocabularyStudyRecord(UUID.randomUUID().toString(), value.kind, value.entryId, value.lookupKey, at, at)
            current = Pending(record, generation).also { pending[record.id] = it }
        }
        val shouldRun = value != null && active
        clock.setActive(shouldRun, nowMs())
        if (running && !shouldRun) checkpoint()
        running = shouldRun
        // A normal Activity finish must not cancel an already requested tail save.
        scope.launch(start = CoroutineStart.UNDISPATCHED) { withContext(NonCancellable) { flush() } }
    }

    private fun checkpoint() {
        val session = current ?: return
        val duration = clock.elapsed(nowMs())
        if (duration == session.latest.durationMs) return
        session.latest = session.latest.copy(durationMs = duration, revision = session.latest.revision + 1,
            updatedAt = maxOf(now(), Instant.parse(session.latest.updatedAt)).toString())
    }

    suspend fun flush(): Boolean {
        checkpoint()
        return writes.withLock {
            if (generation != operations.generation.value) { restored(); return@withLock true }
            var success = true
            for (session in pending.values.toList()) {
                try {
                    if (!session.inserted) { repository.begin(session.initial, session.generation); session.inserted = true; session.savedRevision = 0 }
                    val record = session.latest
                    if (record.revision > session.savedRevision) { repository.save(record, session.generation); session.savedRevision = record.revision }
                    if (session !== current && session.savedRevision == session.latest.revision) pending.remove(record.id)
                } catch (cancelled: CancellationException) { throw cancelled }
                catch (_: Exception) { if (session.generation == operations.generation.value) success = false }
            }
            mutableError.value = if (success) null else "词汇浏览时长保存失败，待保存时长仍在。请重试。"
            success
        }
    }

    suspend fun pauseAndFlush() {
        clock.setActive(false, nowMs()); running = false; checkpoint()
        check(flush()) { "Vocabulary timing save failed" }
    }

    suspend fun clearLookup() = writes.withLock {
        repository.clearLookup(operations.generation.value)
        forget { it.initial.kind == "lookup" }
    }

    suspend fun deleteEntry(id: String, delete: suspend () -> Unit) = writes.withLock {
        delete()
        forget { it.initial.entryId == id }
    }

    private fun forget(predicate: (Pending) -> Boolean) {
        if (current?.let(predicate) == true) { current = null; target = null; clock = PracticeClock(); running = false }
        pending.entries.removeAll { predicate(it.value) }
        if (pending.values.none { it.savedRevision < it.latest.revision }) mutableError.value = null
    }

    fun restored() {
        clock.setActive(false, nowMs()); clock = PracticeClock(); running = false
        target = null; current = null; pending.clear(); generation = operations.generation.value; mutableError.value = null
    }
}
