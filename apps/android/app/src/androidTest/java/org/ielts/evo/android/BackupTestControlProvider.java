package org.ielts.evo.android;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.DocumentsContract;
import java.io.File;

/** Test-only control channel; DocumentsProvider retains its platform permission. */
public final class BackupTestControlProvider extends ContentProvider {
    @Override public boolean onCreate() { return true; }
    @Override public Bundle call(String method, String arg, Bundle extras) {
        File folder = new File(getContext().getCacheDir(), "test-documents");
        File[] files = folder.listFiles();
        Bundle result = new Bundle();
        switch (method) {
            case "import":
                if (!folder.isDirectory() && !folder.mkdirs()) throw new IllegalStateException("Cannot create test documents");
                String imported = "file-" + java.util.UUID.randomUUID();
                try {
                    java.nio.file.Files.write(new File(folder, imported).toPath(), extras.getByteArray("bytes"));
                    java.nio.file.Files.write(new File(folder, imported + ".name").toPath(), "P3-02 test backup.zip".getBytes(java.nio.charset.StandardCharsets.UTF_8));
                } catch (java.io.IOException error) { throw new IllegalStateException(error); }
                BackupTestDocumentsProvider.lastDocument = imported;
                return result;
            case "configure": BackupTestDocumentsProvider.failure = arg == null ? "" : arg; return result;
            case "reset":
                if (files != null) for (File file : files) {
                    if (!file.delete()) throw new IllegalStateException("Cannot reset test document");
                }
                BackupTestDocumentsProvider.failure = "";
                BackupTestDocumentsProvider.lastDocument = null;
                return result;
            case "result":
                String id = BackupTestDocumentsProvider.lastDocument;
                if (id != null) result.putString("uri", DocumentsContract.buildDocumentUri(
                    "org.ielts.evo.android.debug.test.backup", id).toString());
                int count = 0;
                if (files != null) for (File file : files) if (file.getName().endsWith(".name")) count++;
                result.putInt("count", count);
                return result;
            default: return super.call(method, arg, extras);
        }
    }
    @Override public Cursor query(Uri uri, String[] projection, String selection, String[] args, String sort) { return null; }
    @Override public String getType(Uri uri) { return null; }
    @Override public Uri insert(Uri uri, ContentValues values) { return null; }
    @Override public int update(Uri uri, ContentValues values, String selection, String[] args) { return 0; }
    @Override public int delete(Uri uri, String selection, String[] args) { return 0; }
}
