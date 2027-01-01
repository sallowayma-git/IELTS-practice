package org.ielts.evo.android

import android.content.res.Configuration
import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import java.io.File
import java.util.regex.Pattern
import java.util.zip.ZipInputStream
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class BackupUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    @get:Rule(order = 1) val failures = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) { runCatching { screenshot("failure-${description.methodName}") } }
    }
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val provider = Uri.parse("content://org.ielts.evo.android.debug.test.backup-control")
    private fun waitFor(tag: String) = compose.waitUntil(20_000) {
        compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    }
    private fun action(tag: String) { compose.onNodeWithTag("settings-list").performScrollToNode(hasTestTag(tag)); compose.onNodeWithTag(tag).performScrollTo().performClick() }
    private fun status(text: String) = compose.waitUntil(20_000) {
        compose.onAllNodes(hasTestTag("backup-status") and hasText(text, substring = true))
            .fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    }
    private fun waitForPicker() = compose.waitUntil(20_000) {
        // Keep advancing Compose's test clock while capture finishes and the
        // LaunchedEffect opens the external Activity. UiDevice.wait alone does
        // not drive the app's pending recomposition under the Compose rule.
        device.hasObject(By.pkg(Pattern.compile(".*documentsui")))
    }
    private fun cancelPicker() {
        waitForPicker()
        // A first Back may dismiss the filename keyboard or the roots drawer.
        // Stop as soon as DocumentsUI leaves, without navigating the app itself.
        repeat(3) {
            device.pressBack()
            if (device.wait(Until.gone(By.pkg(Pattern.compile(".*documentsui"))), 2_000)) return
        }
        error("System picker did not close after cancellation")
    }
    @Before fun prepare() {
        app.database.clearAllTables()
        runBlocking {
            seedBackupFixture(app.database, if (InstrumentationRegistry.getArguments().getString("learningDataExport") == "true") learningDataBefore() else fourteenTableFixture())
            app.preferences.setTheme("system")
        }
        app.contentResolver.call(provider, "reset", null, null)
        waitFor("library-list"); compose.onNodeWithTag("nav-SETTINGS").performClick(); waitFor("settings-list")
    }
    private fun clickSystem(selector: BySelector, missing: String) {
        repeat(5) {
            device.waitForIdle()
            try {
                val bounds = device.wait(Until.findObject(selector), 2_000)?.visibleBounds
                if (bounds != null && !bounds.isEmpty) {
                    // Do not keep an accessibility-node reference across the
                    // click: opening the drawer immediately replaces its tree.
                    check(device.click(bounds.centerX(), bounds.centerY()))
                    return
                }
            } catch (_: StaleObjectException) {
                // Only locating the control is retried; no click was injected.
            }
        }
        error(missing)
    }
    private fun chooseAndSave() {
        val roots = By.text("EVO backup tests")
        waitForPicker()
        if (!device.hasObject(roots)) {
            clickSystem(By.desc(Pattern.compile("Show roots|Open navigation drawer", Pattern.CASE_INSENSITIVE)),
                "Missing document roots control")
        }
        clickSystem(roots, "Missing test document provider")
        clickSystem(By.text(Pattern.compile("save", Pattern.CASE_INSENSITIVE)), "Missing system Save action")
    }
    private fun exported(): BackupSnapshot {
        val uri = Uri.parse(requireNotNull(app.contentResolver.call(provider, "result", null, null)!!.getString("uri")))
        ZipInputStream(app.contentResolver.openInputStream(uri)!!).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                if (entry.name == "learning-data.json") return EvoJson.decodeFromString(zip.readBytes().toString(Charsets.UTF_8))
            }
        }
        error("Missing backup payload")
    }
    private fun screenshot(name: String) {
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        File(directory, "backup-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }
    @Test fun systemPickerCancelRecreationAndSavePreserveAllData() {
        val before = runBlocking { app.backups.capture() }
        action("backup-export")
        cancelPicker(); status("取消")
        assertEquals(before, runBlocking { app.backups.capture() })
        val previous = compose.activity
        action("backup-export")
        waitForPicker()
        try {
            // Recreate through a real configuration change while DocumentsUI
            // owns the foreground. ActivityScenario.recreate waits for an idle
            // target Activity and cannot drive this external-Activity flow.
            device.setOrientationLeft()
            chooseAndSave(); status("已保存并验证")
            compose.waitUntil(20_000) { compose.runOnUiThread {
                androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance()
                    .getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED)
                    .filterIsInstance<MainActivity>().any { it !== previous }
            } }
        } finally { device.setOrientationNatural(); device.unfreezeRotation() }
        assertEquals(before, exported()); assertEquals(before, runBlocking { app.backups.capture() })
        assertEquals(1, app.contentResolver.call(provider, "result", null, null)!!.getInt("count"))
        assertEquals("system", runBlocking { app.preferences.theme.first() })
        screenshot("saved-and-verified")
    }
    @Test fun providerFailuresRemainRetryableAndNeverAlterLearningData() {
        val before = runBlocking { app.backups.capture() }
        for (failure in listOf("open", "read", "corrupt")) {
            app.contentResolver.call(provider, "configure", failure, null)
            action("backup-export"); chooseAndSave(); status("未完成")
            assertEquals(before, runBlocking { app.backups.capture() })
        }
        screenshot("provider-failure")
        app.contentResolver.call(provider, "configure", "", null)
        action("backup-export"); chooseAndSave(); status("已保存并验证")
        assertEquals(before, exported())
    }
    @Test fun backupControlsRemainUsable() {
        runBlocking { app.preferences.setTheme("dark") }
        device.setOrientationNatural()
        device.waitForIdle()
        val naturalLandscape = device.displayWidth > device.displayHeight
        try {
            for (rotated in listOf(false, true)) {
                if (rotated) device.setOrientationLeft() else device.setOrientationNatural()
                val landscape = if (rotated) !naturalLandscape else naturalLandscape
                val expected = if (landscape) Configuration.ORIENTATION_LANDSCAPE else Configuration.ORIENTATION_PORTRAIT
                compose.waitUntil(20_000) {
                    (device.displayWidth > device.displayHeight) == landscape && compose.runOnUiThread {
                        androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance()
                            .getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED).filterIsInstance<MainActivity>()
                            .any { it.resources.configuration.orientation == expected && it.window.decorView.let { view ->
                                view.isAttachedToWindow && !view.isLayoutRequested && (view.width > view.height) == landscape
                            } }
                    }
                }
                compose.waitForIdle(); waitFor("settings-list")
                compose.onNodeWithTag("settings-list").performScrollToNode(hasTestTag("backup-export"))
                compose.onNodeWithTag("backup-export").performScrollTo().assertIsDisplayed().assertIsEnabled()
                screenshot(if (landscape) "controls-landscape" else "controls-portrait")
            }
        } finally { device.setOrientationNatural(); device.unfreezeRotation() }
        assertEquals(fourteenTableFixture(), runBlocking { app.backups.capture() })
    }
}
