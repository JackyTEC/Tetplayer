package io.github.jackytec.tetplayer;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.util.Log;
import android.webkit.MimeTypeMap;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.List;

/**
 * Files other apps hand over, and files of ours that other apps open. As a
 * provider it only gives out files it was asked to show, read-only.
 */
public final class Files extends ContentProvider {
    private static final String TAG = "tetplayer";

    // --- from other apps ---

    static void importAll(Context c, List<Uri> uris) {
        new Thread(
                        () -> {
                            StringBuilder out = new StringBuilder();
                            for (Uri u : uris) {
                                File f = realPath(c, u);
                                if (f == null) {
                                    f = keep(c, u, sharedFolder(c));
                                }
                                if (f != null) {
                                    out.append(f.getAbsolutePath()).append('\n');
                                }
                            }
                            if (out.length() > 0) {
                                Native.files(out.toString());
                            }
                        },
                        "shared files")
                .start();
    }

    static void pickedImage(Context c, Uri uri) {
        if (uri == null) {
            Native.picked(null);
            return;
        }
        new Thread(
                        () -> {
                            File dir = new File(c.getCacheDir(), "picked");
                            File[] old = dir.listFiles();
                            if (old != null) {
                                for (File f : old) {
                                    f.delete();
                                }
                            }
                            File f = keep(c, uri, dir);
                            Native.picked(f == null ? null : f.getAbsolutePath());
                        },
                        "picked image")
                .start();
    }

    /** The file itself, if Tetplayer can read it where it is. */
    private static File realPath(Context c, Uri u) {
        String path = null;
        try {
            if ("file".equals(u.getScheme())) {
                path = u.getPath();
            } else if (DocumentsContract.isDocumentUri(c, u)
                    && "com.android.externalstorage.documents".equals(u.getAuthority())) {
                String id = DocumentsContract.getDocumentId(u);
                int colon = id.indexOf(':');
                String volume = id.substring(0, colon);
                String root =
                        volume.equals("primary")
                                ? Environment.getExternalStorageDirectory().getAbsolutePath()
                                : "/storage/" + volume;
                path = root + "/" + id.substring(colon + 1);
            } else {
                try (Cursor q =
                        c.getContentResolver().query(u, new String[] {"_data"}, null, null, null)) {
                    int column = q == null ? -1 : q.getColumnIndex("_data");
                    if (column >= 0 && q.moveToFirst()) {
                        path = q.getString(column);
                    }
                }
            }
        } catch (RuntimeException e) {
            Log.i(TAG, "No path for " + u);
        }
        if (path == null) {
            return null;
        }
        File f = new File(path);
        // Another app's private files are not worth pointing the library at.
        boolean lasting = f.getAbsolutePath().startsWith("/storage/");
        return lasting && f.isFile() && f.canRead() ? f : null;
    }

    private static File sharedFolder(Context c) {
        if (Shell.hasStorage()) {
            File music =
                    Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC);
            return new File(music, "Tetplayer");
        }
        return new File(c.getFilesDir(), "shared");
    }

    /** Copies what another app only lends. */
    private static File keep(Context c, Uri u, File dir) {
        String name = null;
        try (Cursor q =
                c.getContentResolver()
                        .query(u, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (q != null && q.moveToFirst()) {
                name = q.getString(0);
            }
        } catch (RuntimeException e) {
            Log.i(TAG, "No name for " + u);
        }
        if (name == null || name.isEmpty()) {
            name = u.getLastPathSegment() == null ? "file" : u.getLastPathSegment();
        }
        name = name.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "_");
        if (name.startsWith(".")) {
            name = "_" + name;
        }
        if (name.lastIndexOf('.') < 0) {
            String ext =
                    MimeTypeMap.getSingleton()
                            .getExtensionFromMimeType(c.getContentResolver().getType(u));
            if (ext != null) {
                name += "." + ext;
            }
        }
        dir.mkdirs();
        File to = new File(dir, name);
        int dot = name.lastIndexOf('.');
        String stem = dot < 0 ? name : name.substring(0, dot);
        String ext = dot < 0 ? "" : name.substring(dot);
        for (int n = 2; to.exists(); n++) {
            to = new File(dir, stem + " (" + n + ")" + ext);
        }
        try (InputStream in = c.getContentResolver().openInputStream(u);
                OutputStream out = new FileOutputStream(to)) {
            if (in == null) {
                throw new IOException("nothing to read");
            }
            byte[] buf = new byte[1 << 16];
            for (int n; (n = in.read(buf)) > 0; ) {
                out.write(buf, 0, n);
            }
            return to;
        } catch (IOException | RuntimeException e) {
            Log.w(TAG, "Could not copy " + u, e);
            to.delete();
            return null;
        }
    }

    // --- to other apps ---

    static Uri uriFor(File f) {
        return new Uri.Builder()
                .scheme("content")
                .authority(Shell.app.getPackageName() + ".files")
                .path(f.getAbsolutePath())
                .build();
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        // Not exported: Android only lets in apps we handed this address to.
        return ParcelFileDescriptor.open(
                new File(uri.getPath()), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] columns, String where, String[] args, String order) {
        File f = new File(uri.getPath());
        String[] names =
                columns != null
                        ? columns
                        : new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        Object[] row = new Object[names.length];
        for (int i = 0; i < names.length; i++) {
            if (names[i].equals(OpenableColumns.DISPLAY_NAME)) {
                row[i] = f.getName();
            } else if (names[i].equals(OpenableColumns.SIZE)) {
                row[i] = f.length();
            }
        }
        MatrixCursor c = new MatrixCursor(names);
        c.addRow(row);
        return c;
    }

    @Override
    public String getType(Uri uri) {
        String name = String.valueOf(uri.getLastPathSegment());
        String type =
                MimeTypeMap.getSingleton()
                        .getMimeTypeFromExtension(name.substring(name.lastIndexOf('.') + 1));
        return type == null ? "text/plain" : type;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri uri, String where, String[] args) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri uri, ContentValues values, String where, String[] args) {
        throw new UnsupportedOperationException();
    }
}
