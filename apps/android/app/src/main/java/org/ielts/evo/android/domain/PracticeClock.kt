package org.ielts.evo.android.domain

/** Counts foreground active time using a monotonic clock, never wall-clock time. */
class PracticeClock(initialMs: Long = 0) {
    private var accumulated = initialMs
    private var startedAt: Long? = null
    fun setActive(active: Boolean, nowMs: Long) {
        if (active && startedAt == null) startedAt = nowMs
        if (!active && startedAt != null) {
            accumulated = elapsed(nowMs)
            startedAt = null
        }
    }
    fun elapsed(nowMs: Long): Long = accumulated + (startedAt?.let { (nowMs - it).coerceAtLeast(0) } ?: 0)
}
