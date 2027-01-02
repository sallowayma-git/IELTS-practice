package org.ielts.evo.android

import android.graphics.Rect
import android.os.SystemClock
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice

/** The remote floating toolbar can move after its accessibility node appears. */
fun clickStableSelectionAction(label: String, completed: (() -> Boolean)? = null) {
    val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    val deadline = SystemClock.uptimeMillis() + 10_000
    var previous: Rect? = null
    var stableSince = 0L
    while (SystemClock.uptimeMillis() < deadline) {
        if (completed?.invoke() == true) return
        try {
            val item = device.findObject(By.text(label))
            val bounds = item?.visibleBounds
            if (bounds != null && !bounds.isEmpty && item.isEnabled) {
                if (bounds != previous) {
                    previous = Rect(bounds)
                    stableSince = SystemClock.uptimeMillis()
                } else if (SystemClock.uptimeMillis() - stableSince >= 400) {
                    check(device.click(bounds.centerX(), bounds.centerY())) { "Native selection tap failed: $label" }
                    if (completed == null) return
                    val activatedBy = minOf(deadline, SystemClock.uptimeMillis() + 2_000)
                    while (SystemClock.uptimeMillis() < activatedBy) {
                        if (completed()) return
                        SystemClock.sleep(100)
                    }
                    // Reacquire a still-visible toolbar after an unhandled system-window tap.
                    previous = null
                }
            } else previous = null
        } catch (_: StaleObjectException) { previous = null }
        SystemClock.sleep(100)
    }
    throw AssertionError("Native selection action did not settle or activate: $label")
}
