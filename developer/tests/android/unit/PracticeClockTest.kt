package org.ielts.evo.android

import org.ielts.evo.android.domain.PracticeClock
import org.junit.Assert.assertEquals
import org.junit.Test

class PracticeClockTest {
    @Test fun backgroundTimeAndManualPausesAreExcluded() {
        val clock = PracticeClock(5000)
        clock.setActive(true, 100)
        assertEquals(6000L, clock.elapsed(1100))
        clock.setActive(false, 1100)
        assertEquals(6000L, clock.elapsed(100_000))
        clock.setActive(false, 200_000)
        clock.setActive(true, 300_000)
        assertEquals(7000L, clock.elapsed(301_000))
        clock.setActive(true, 301_000)
        assertEquals(8000L, clock.elapsed(302_000))
    }
    @Test fun reopeningStartsFromDurableDuration() {
        val clock = PracticeClock(12000)
        assertEquals(12000L, clock.elapsed(5_000_000))
        clock.setActive(true, 5_000_000)
        assertEquals(13000L, clock.elapsed(5_001_000))
    }
}
