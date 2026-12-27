package org.ielts.evo.android

import android.net.Uri
import android.os.Bundle
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.*
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.regex.Pattern
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*
import org.junit.*
import org.junit.Assert.*

internal fun restoreTestArchive(snapshot: BackupSnapshot = backupFixture()): ByteArray {
    val output = ByteArrayOutputStream()
    val payload = EvoJson.encodeToString(snapshot).toByteArray()
    val manifest = BackupManifest(exportedAt = "2026-12-23T00:02:00Z", applicationId = BuildConfig.APPLICATION_ID,
        versionName = "0.2.0-beta.3", versionCode = 4, counts = snapshot.counts(), payloadSha256 = BackupArchive.sha256(payload))
    ZipOutputStream(output).use { zip ->
        for ((name, value) in listOf("manifest.json" to EvoJson.encodeToString(manifest).toByteArray(), "learning-data.json" to payload)) {
            zip.putNextEntry(ZipEntry(name)); zip.write(value); zip.closeEntry()
        }
    }
    return output.toByteArray()
}

internal fun selectBackupDocument(device: UiDevice, name: BySelector, rotateBeforeSelection: Boolean = false) {
    fun click(selector: BySelector) {
        repeat(5) {
            device.waitForIdle()
            try {
                val bounds = device.wait(Until.findObject(selector), 2_000)?.visibleBounds
                if (bounds != null && !bounds.isEmpty) {
                    check(device.click(bounds.centerX(), bounds.centerY())); return
                }
            } catch (_: StaleObjectException) { /* no click was injected */ }
        }
        error("Missing document picker control: $selector")
    }
    val root = By.text("EVO backup tests")
    if (!device.hasObject(root)) click(By.desc(Pattern.compile("Show roots|Open navigation drawer", Pattern.CASE_INSENSITIVE)))
    click(root)
    // At 200% font size, a grid tile's filename can fall below the landscape
    // viewport. Use the picker's list control so selection targets a visible
    // filename after rotation instead of depending on a clipped grid label.
    val listView = By.desc("List view")
    if (device.wait(Until.hasObject(listView), 2_000)) {
        click(listView)
        check(device.wait(Until.hasObject(By.desc("Grid view")), 5_000)) { "Document picker did not enter list view" }
    }
    check(device.wait(Until.hasObject(name), 10_000)) { "Backup directory did not load: $name" }
    if (rotateBeforeSelection) {
        // Rotate an observed directory, then reacquire its document after the
        // picker activity is recreated. Never use bounds from before rotation.
        device.setOrientationLeft()
        device.waitForIdle()
    }
    click(name)
}

class RestoreUiTest {
    @get:Rule(order = 0) val compose = createAndroidComposeRule<MainActivity>()
    @get:Rule(order = 1) val failureEvidence = object : org.junit.rules.TestWatcher() {
        override fun failed(error: Throwable, description: org.junit.runner.Description) {
            runCatching { screenshot("failure-${description.methodName}") }
            runCatching {
                val folder = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
                device.dumpWindowHierarchy(File(folder, "restore-failure-${description.methodName}.xml"))
            }
        }
    }
    private val app get() = ApplicationProvider.getApplicationContext<EvoApplication>()
    private val device get() = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val provider = Uri.parse("content://org.ielts.evo.android.debug.test.backup-control")
    private fun waitFor(tag: String) = compose.waitUntil(20_000) {
        compose.onAllNodesWithTag(tag).fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    }
    private fun action(tag: String) {
        compose.onNodeWithTag("settings-list").performScrollToNode(hasTestTag(tag))
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }
    private fun source(bytes: ByteArray = restoreTestArchive()) {
        app.contentResolver.call(provider, "reset", null, null)
        app.contentResolver.call(provider, "import", null, Bundle().apply { putByteArray("bytes", bytes) })
    }
    private fun picker() = compose.waitUntil(20_000) { device.hasObject(By.pkg(Pattern.compile(".*documentsui"))) }
    private fun choose() {
        picker()
        selectBackupDocument(device, By.text("P3-02 test backup.zip"))
        waitFor("restore-preview")
    }
    private fun status(value: String) = compose.waitUntil(20_000) {
        compose.onAllNodes(hasTestTag("restore-status") and hasText(value, substring = true))
            .fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
    }
    private fun screenshot(name: String) {
        compose.waitForIdle()
        device.waitForIdle()
        val directory = File(app.getExternalFilesDir(null), "screenshots").apply { mkdirs() }
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        File(directory, "restore-$name.png").outputStream().use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }
    @Before fun prepare() {
        app.database.clearAllTables()
        runBlocking { seedBackupFixture(app.database, backupFixture().copy(attempts = emptyList())); app.preferences.setTheme("system") }
        source(); waitFor("library-list"); compose.onNodeWithTag("nav-SETTINGS").performClick(); waitFor("settings-list")
    }
    @Test fun systemPickerPreviewCancellationAndConfirmationReplaceExactlyOnce() {
        val before = runBlocking { app.backups.capture() }
        action("backup-restore"); picker()
        for (attempt in 0..2) {
            device.pressBack()
            if (device.wait(Until.gone(By.pkg(Pattern.compile(".*documentsui"))), 2_000)) break
        }
        status("取消")
        assertEquals(before, runBlocking { app.backups.capture() })
        action("backup-restore"); choose()
        action("restore-review-confirm"); compose.onNodeWithTag("restore-confirm-cancel").performClick()
        assertEquals(before, runBlocking { app.backups.capture() })
        action("restore-cancel"); status("取消")
        action("backup-restore"); choose()
        compose.onNodeWithTag("restore-backup-counts").assertTextContains("1 条单篇历史", substring = true)
        action("restore-review-confirm"); compose.onNodeWithTag("restore-confirm").performClick(); status("已完整恢复")
        assertEquals(backupFixture(), runBlocking { app.backups.capture() })
        assertEquals("system", runBlocking { app.preferences.theme.first() })
        screenshot("restored")
    }
    @Test fun providerFailurePreservesDataAndEmptyBackupRequiresExplicitConfirmation() {
        val before = runBlocking { app.backups.capture() }
        app.contentResolver.call(provider, "configure", "read", null)
        action("backup-restore"); picker()
        selectBackupDocument(device, By.text("P3-02 test backup.zip"))
        status("未改变"); assertEquals(before, runBlocking { app.backups.capture() })
        source(restoreTestArchive(BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())))
        action("backup-restore"); choose(); action("restore-review-confirm")
        compose.onNodeWithText("空备份将清空全部学习数据。").assertExists()
        compose.onNodeWithTag("restore-confirm").performClick(); status("已完整恢复")
        assertEquals(BackupCounts(0, 0, 0, 0), runBlocking { app.backups.capture().counts() })
    }
    @Test fun restoreControlsRemainUsable() {
        runBlocking { app.preferences.setTheme("dark") }
        val before = runBlocking { app.backups.capture() }
        try {
            action("backup-restore"); picker()
            selectBackupDocument(device, By.text("P3-02 test backup.zip"), rotateBeforeSelection = true)
            waitFor("restore-preview")
            action("restore-review-confirm")
            screenshot("dark-confirm-landscape")
            compose.onNodeWithTag("restore-confirm-cancel").performClick()
            device.setOrientationNatural(); device.waitForIdle()
            action("restore-review-confirm"); screenshot("dark-confirm-portrait")
            compose.onNodeWithTag("restore-confirm-cancel").performClick()
            action("restore-cancel"); status("取消")
            assertEquals(before, runBlocking { app.backups.capture() })
        } finally { device.setOrientationNatural(); device.unfreezeRotation() }
    }

    @Test fun legacyPreviewWarnsAboutClearingSetsAndOnlyConfirmationReplacesThem() {
        app.database.clearAllTables()
        runBlocking { seedBackupFixture(app.database, sixTableFixture()) }
        val output = ByteArrayOutputStream()
        val assets = InstrumentationRegistry.getInstrumentation().context.assets
        ZipOutputStream(output).use { zip ->
            for ((name, resource) in listOf("manifest.json" to "backup-v1-manifest.json", "learning-data.json" to "backup-v1-learning-data.json")) {
                zip.putNextEntry(ZipEntry(name)); assets.open(resource).use { it.copyTo(zip) }; zip.closeEntry()
            }
        }
        source(output.toByteArray())
        action("backup-restore"); choose()
        compose.onNodeWithText("旧格式备份不含套题记录：恢复后将清空本机套题草稿和套题历史。").assertExists()
        compose.onNodeWithTag("restore-local-counts").assertTextContains("1 份套题草稿、1 条套题历史", substring = true)
        compose.onNodeWithTag("restore-backup-counts").assertTextContains("0 份套题草稿、0 条套题历史", substring = true)
        action("restore-review-confirm")
        compose.onNodeWithText("此旧备份不含套题数据，现有套题草稿和套题历史将全部清空。").assertExists()
        compose.onNodeWithTag("restore-confirm-cancel").performClick()
        action("restore-cancel"); status("取消")
        assertEquals(sixTableFixture(), runBlocking { app.backups.capture() })
        action("backup-restore"); choose(); action("restore-review-confirm")
        compose.onNodeWithTag("restore-confirm").performClick(); status("已完整恢复")
        assertEquals(backupFixture(), runBlocking { app.backups.capture() })
    }
}
