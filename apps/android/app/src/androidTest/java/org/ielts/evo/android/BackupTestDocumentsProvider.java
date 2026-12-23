package org.ielts.evo.android;

import android.database.Cursor;
import android.database.MatrixCursor;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract.Document;
import android.provider.DocumentsContract.Root;
import android.provider.DocumentsProvider;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;

/** Test APK only: runs independently of the target APK and its Kotlin runtime. */
public final class BackupTestDocumentsProvider extends DocumentsProvider {
    static volatile String failure = "";
    static volatile String lastDocument;
    private File folder() {
        File folder = new File(getContext().getCacheDir(), "test-documents");
        if (!folder.isDirectory() && !folder.mkdirs()) throw new IllegalStateException("Test storage unavailable");
        return folder;
    }
    @Override public boolean onCreate() { return true; }
    private static void addRow(MatrixCursor cursor, Map<String, Object> values) {
        MatrixCursor.RowBuilder row = cursor.newRow();
        for (String column : cursor.getColumnNames()) row.add(values.get(column));
    }
    @Override public Cursor queryRoots(String[] projection) {
        MatrixCursor cursor = new MatrixCursor(projection != null ? projection : new String[] {
            Root.COLUMN_ROOT_ID, Root.COLUMN_TITLE, Root.COLUMN_DOCUMENT_ID,
            Root.COLUMN_MIME_TYPES, Root.COLUMN_FLAGS, Root.COLUMN_ICON});
        Map<String, Object> row = new HashMap<>();
        row.put(Root.COLUMN_ROOT_ID, "backups"); row.put(Root.COLUMN_TITLE, "EVO backup tests");
        row.put(Root.COLUMN_DOCUMENT_ID, "root"); row.put(Root.COLUMN_MIME_TYPES, "application/zip");
        row.put(Root.COLUMN_FLAGS, Root.FLAG_SUPPORTS_CREATE | Root.FLAG_LOCAL_ONLY);
        row.put(Root.COLUMN_ICON, android.R.drawable.ic_menu_save);
        addRow(cursor, row);
        return cursor;
    }
    private MatrixCursor cursor(String[] projection) {
        return new MatrixCursor(projection != null ? projection : new String[] {
            Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
            Document.COLUMN_FLAGS, Document.COLUMN_SIZE});
    }
    private void row(MatrixCursor cursor, String id) throws FileNotFoundException {
        boolean directory = "root".equals(id);
        Map<String, Object> row = new HashMap<>();
        row.put(Document.COLUMN_DOCUMENT_ID, id);
        try {
            row.put(Document.COLUMN_DISPLAY_NAME, directory ? "EVO backup tests" :
                new String(Files.readAllBytes(new File(folder(), id + ".name").toPath()), StandardCharsets.UTF_8));
        } catch (IOException error) { throw new FileNotFoundException(error.toString()); }
        row.put(Document.COLUMN_MIME_TYPE, directory ? Document.MIME_TYPE_DIR : "application/zip");
        row.put(Document.COLUMN_FLAGS, directory ? Document.FLAG_DIR_SUPPORTS_CREATE : Document.FLAG_SUPPORTS_WRITE);
        row.put(Document.COLUMN_SIZE, directory ? 0L : new File(folder(), id).length());
        addRow(cursor, row);
    }
    @Override public Cursor queryDocument(String id, String[] projection) throws FileNotFoundException {
        MatrixCursor cursor = cursor(projection); row(cursor, id); return cursor;
    }
    @Override public Cursor queryChildDocuments(String parent, String[] projection, String sortOrder) throws FileNotFoundException {
        MatrixCursor cursor = cursor(projection);
        File[] files = folder().listFiles();
        if (files != null) for (File file : files) {
            if (file.getName().startsWith("file-") && !file.getName().endsWith(".name")) row(cursor, file.getName());
        }
        return cursor;
    }
    @Override public String createDocument(String parent, String mimeType, String displayName) throws FileNotFoundException {
        if (!"root".equals(parent)) throw new FileNotFoundException("Unknown parent");
        String id = "file-" + UUID.randomUUID();
        try {
            Files.write(new File(folder(), id).toPath(), new byte[0]);
            Files.write(new File(folder(), id + ".name").toPath(), displayName.getBytes(StandardCharsets.UTF_8));
        } catch (IOException error) { throw new FileNotFoundException(error.toString()); }
        lastDocument = id;
        return id;
    }
    @Override public ParcelFileDescriptor openDocument(String id, String mode, CancellationSignal signal) throws FileNotFoundException {
        if (!id.startsWith("file-") || id.contains("/") || id.contains("\\")) throw new FileNotFoundException("Unknown document");
        boolean writing = mode.contains("w");
        if ((writing && "open".equals(failure)) || (!writing && "read".equals(failure))) {
            throw new FileNotFoundException("Injected provider failure");
        }
        File file = new File(folder(), id);
        if (!writing && "corrupt".equals(failure)) {
            file = new File(folder(), "corrupt");
            try { Files.write(file.toPath(), "incomplete".getBytes(StandardCharsets.UTF_8)); }
            catch (IOException error) { throw new FileNotFoundException(error.toString()); }
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(mode));
    }
}
