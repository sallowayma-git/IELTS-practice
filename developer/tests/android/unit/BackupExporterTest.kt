package org.ielts.evo.android

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.nio.file.Files
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class BackupExporterTest {
    private class Destination(var failure: String = "") : BackupDestination {
        var bytes = byteArrayOf()
        var closed = false
        override fun openOutput(destination: String): OutputStream {
            if (failure == "open") throw IOException("Unavailable")
            return object : ByteArrayOutputStream() {
                override fun write(buffer: ByteArray, offset: Int, count: Int) {
                    if (failure == "write") throw IOException("Full")
                    super.write(buffer, offset, count)
                }
                override fun close() {
                    if (failure == "close") throw IOException("Close failed")
                    closed = true; bytes = toByteArray(); super.close()
                }
            }
        }
        override fun openInput(destination: String): InputStream {
            check(closed)
            if (failure == "read") throw IOException("Read failed")
            return ByteArrayInputStream(if (failure == "corrupt") byteArrayOf(1, 2) else bytes)
        }
    }

    private fun exercise(failure: String = "", test: suspend (FileBackupExporter, Destination, File) -> Unit) = runBlocking {
        val folder = Files.createTempDirectory("evo-backup-test").toFile()
        val destination = Destination(failure)
        try { test(FileBackupExporter(folder, destination, "app", "test", 4), destination, folder) }
        finally { folder.listFiles()?.forEach { it.delete() }; folder.delete() }
    }
    private val empty = BackupSnapshotV1(emptyList(), emptyList(), emptyList(), emptyList())

    @Test fun successRequiresCloseAndExactReadback() = exercise { exporter, destination, _ ->
        val backup = exporter.prepare(empty)
        exporter.save(backup, "target")
        assertEquals(backup.sha256, BackupArchive.sha256(destination.bytes)); assertTrue(destination.closed)
        exporter.discard(backup); assertFalse(backup.file.exists())
    }

    @Test fun openingFailureDoesNotProduceSuccess() = failure("open")
    @Test fun writeFailureDoesNotProduceSuccess() = failure("write")
    @Test fun closeFailureDoesNotProduceSuccess() = failure("close")
    @Test fun unreadableOrCorruptedDestinationDoesNotProduceSuccess() { failure("read"); failure("corrupt") }

    private fun failure(mode: String) = exercise(mode) { exporter, destination, _ ->
        val backup = exporter.prepare(empty)
        try { exporter.save(backup, "target"); fail("Expected $mode failure") } catch (_: Exception) {}
        exporter.discard(backup); assertFalse(backup.file.exists())
        destination.failure = ""
        val retry = exporter.prepare(empty); exporter.save(retry, "retry"); exporter.discard(retry)
    }

    @Test fun startupRemovesOnlyOwnedInterruptedFilesAndPreparationFailureCleansUp() = exercise { exporter, _, folder ->
        File(folder, "backup-interrupted.zip").writeText("partial")
        val unrelated = File(folder, "unrelated.txt").apply { writeText("retain") }
        exporter.initialize()
        assertEquals(listOf(unrelated), folder.listFiles()!!.toList())
        val invalid = BackupSnapshotV1(listOf(BackupDraft("asset", "draft", 0, "bad", "bad", "bad")), emptyList(), emptyList(), emptyList())
        try { exporter.prepare(invalid); fail("Expected invalid snapshot") } catch (_: IllegalArgumentException) {}
        assertEquals(listOf(unrelated), folder.listFiles()!!.toList())
    }
}
