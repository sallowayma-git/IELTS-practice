package org.ielts.evo.android

import android.database.Cursor
import android.content.ContentProvider
import android.content.ContentValues
import android.net.Uri
import android.database.MatrixCursor
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Root
import android.provider.DocumentsContract
import android.provider.DocumentsProvider
import java.io.File
import java.io.FileNotFoundException
import java.util.UUID

/** Installed only in the instrumentation APK, never in the application. */
class BackupTestDocumentsProvider : DocumentsProvider() {
    private val folder get() = File(requireNotNull(context).cacheDir, "test-documents").apply { mkdirs() }
    companion object {
        var failure = ""
        var lastDocument: String? = null
    }
    override fun onCreate() = true
    override fun queryRoots(projection: Array<out String>?): Cursor = MatrixCursor(projection ?: arrayOf(
        Root.COLUMN_ROOT_ID, Root.COLUMN_TITLE, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_MIME_TYPES, Root.COLUMN_FLAGS, Root.COLUMN_ICON,
    )).apply {
        newRow().add(Root.COLUMN_ROOT_ID, "backups").add(Root.COLUMN_TITLE, "EVO backup tests")
            .add(Root.COLUMN_DOCUMENT_ID, "root").add(Root.COLUMN_MIME_TYPES, "application/zip")
            .add(Root.COLUMN_FLAGS, Root.FLAG_SUPPORTS_CREATE or Root.FLAG_LOCAL_ONLY).add(Root.COLUMN_ICON, android.R.drawable.ic_menu_save)
    }
    private fun columns(projection: Array<out String>?) = projection ?: arrayOf(
        Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_FLAGS, Document.COLUMN_SIZE,
    )
    private fun row(cursor: MatrixCursor, id: String) {
        val directory = id == "root"
        cursor.newRow().add(Document.COLUMN_DOCUMENT_ID, id)
            .add(Document.COLUMN_DISPLAY_NAME, if (directory) "EVO backup tests" else File(folder, "$id.name").readText())
            .add(Document.COLUMN_MIME_TYPE, if (directory) Document.MIME_TYPE_DIR else "application/zip")
            .add(Document.COLUMN_FLAGS, if (directory) Document.FLAG_DIR_SUPPORTS_CREATE else Document.FLAG_SUPPORTS_WRITE)
            .add(Document.COLUMN_SIZE, if (directory) 0 else File(folder, id).length())
    }
    override fun queryDocument(documentId: String, projection: Array<out String>?): Cursor = MatrixCursor(columns(projection)).apply { row(this, documentId) }
    override fun queryChildDocuments(parentDocumentId: String, projection: Array<out String>?, sortOrder: String?): Cursor =
        MatrixCursor(columns(projection)).apply { folder.listFiles()?.filter { it.name.startsWith("file-") && !it.name.endsWith(".name") }?.forEach { row(this, it.name) } }
    override fun createDocument(parentDocumentId: String, mimeType: String, displayName: String): String {
        require(parentDocumentId == "root")
        val id = "file-${UUID.randomUUID()}"
        File(folder, id).writeBytes(byteArrayOf()); File(folder, "$id.name").writeText(displayName)
        lastDocument = id
        return id
    }
    override fun openDocument(documentId: String, mode: String, signal: CancellationSignal?): ParcelFileDescriptor {
        require(documentId.startsWith("file-") && !documentId.contains('/') && !documentId.contains('\\'))
        val writing = mode.contains('w')
        if ((writing && failure == "open") || (!writing && failure == "read")) throw FileNotFoundException("Injected provider failure")
        val file = if (!writing && failure == "corrupt") File(folder, "corrupt").apply { writeText("incomplete") } else File(folder, documentId)
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(mode))
    }
}

/** Test-only control channel; the document provider retains platform-required protection. */
class BackupTestControlProvider : ContentProvider() {
    private val folder get() = File(requireNotNull(context).cacheDir, "test-documents").apply { mkdirs() }
    override fun onCreate() = true
    override fun call(method: String, arg: String?, extras: Bundle?): Bundle? = when (method) {
        "configure" -> { BackupTestDocumentsProvider.failure = arg ?: ""; Bundle() }
        "reset" -> { folder.listFiles()?.forEach { it.delete() }; BackupTestDocumentsProvider.failure = ""; BackupTestDocumentsProvider.lastDocument = null; Bundle() }
        "result" -> Bundle().apply {
            putString("uri", BackupTestDocumentsProvider.lastDocument?.let { DocumentsContract.buildDocumentUri("org.ielts.evo.android.debug.test.backup", it).toString() })
            putInt("count", folder.listFiles()?.count { it.name.endsWith(".name") } ?: 0)
        }
        else -> super.call(method, arg, extras)
    }
    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor? = null
    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0
}
