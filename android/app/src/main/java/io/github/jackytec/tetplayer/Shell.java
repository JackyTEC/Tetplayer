package io.github.jackytec.tetplayer;

import android.Manifest;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.os.storage.StorageManager;
import android.os.storage.StorageVolume;
import android.provider.DocumentsContract;
import android.provider.MediaStore;
import android.provider.Settings;
import android.util.Log;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.Window;
import android.view.WindowInsetsController;
import android.webkit.MimeTypeMap;
import java.io.File;
import java.lang.reflect.Method;

/** What Rust asks of Android. Called from Rust's threads; see src/android/jni.rs. */
final class Shell {
    private static final String TAG = "tetplayer";

    static Context app;
    static MainActivity activity;
    static final Handler main = new Handler(Looper.getMainLooper());
    private static boolean lightPage;

    private Shell() {}

    static void init(Context context) {
        app = context.getApplicationContext();
    }

    private interface OnPage {
        void run(MainActivity a);
    }

    private static void onPage(OnPage what) {
        main.post(
                () -> {
                    if (activity != null) {
                        what.run(activity);
                    }
                });
    }

    // --- the page ---

    static void keyboard(boolean show) {
        onPage(a -> a.screen.keyboard(show));
    }

    /** Dark icons in the system's bars for light themes, and the other way round. */
    static void bars(boolean light) {
        main.post(
                () -> {
                    lightPage = light;
                    applyBars();
                });
    }

    @SuppressWarnings("deprecation")
    static void applyBars() {
        if (activity == null) {
            return;
        }
        Window w = activity.getWindow();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController c = w.getInsetsController();
            if (c != null) {
                int both =
                        WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                c.setSystemBarsAppearance(lightPage ? both : 0, both);
            }
        } else {
            View v = w.getDecorView();
            int both =
                    View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            int now = v.getSystemUiVisibility();
            v.setSystemUiVisibility(lightPage ? now | both : now & ~both);
        }
    }

    static void haptic() {
        onPage(a -> a.screen.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS));
    }

    static void leave() {
        onPage(a -> a.moveTaskToBack(true));
    }

    /** Ends the process and opens the app again. */
    static void restart() {
        main.post(
                () -> {
                    Intent i = app.getPackageManager().getLaunchIntentForPackage(app.getPackageName());
                    if (i != null) {
                        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
                        (activity != null ? activity : app).startActivity(i);
                    }
                    PlaybackService.stopNow();
                    main.postDelayed(() -> Process.killProcess(Process.myPid()), 150);
                });
    }

    // --- clipboard ---

    static void copy(String text) {
        main.post(
                () -> {
                    ClipboardManager c = app.getSystemService(ClipboardManager.class);
                    c.setPrimaryClip(ClipData.newPlainText("Tetplayer", text));
                });
    }

    static String paste() {
        try {
            ClipData d = app.getSystemService(ClipboardManager.class).getPrimaryClip();
            if (d != null && d.getItemCount() > 0) {
                CharSequence t = d.getItemAt(0).coerceToText(app);
                return t == null ? "" : t.toString();
            }
        } catch (RuntimeException e) {
            Log.w(TAG, "Could not read the clipboard", e);
        }
        return "";
    }

    // --- opening things elsewhere ---

    private static boolean open(Intent i) {
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            app.startActivity(i);
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            Log.w(TAG, "Nothing opens " + i, e);
            return false;
        }
    }

    static boolean openUrl(String url) {
        return open(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
    }

    static boolean openFile(String path) {
        File f = new File(path);
        if (f.isDirectory()) {
            return openFolder(path);
        }
        String name = f.getName();
        String ext = name.substring(name.lastIndexOf('.') + 1).toLowerCase(java.util.Locale.ROOT);
        String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext);
        if (type == null) {
            type = "text/plain";
        }
        Intent i = new Intent(Intent.ACTION_VIEW);
        i.setDataAndType(Files.uriFor(f), type);
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        return open(Intent.createChooser(i, name));
    }

    /** Shows a folder in the phone's Files app. */
    static boolean openFolder(String path) {
        String root = Environment.getExternalStorageDirectory().getAbsolutePath();
        String id;
        if (path.equals(root)) {
            id = "primary:";
        } else if (path.startsWith(root + "/")) {
            id = "primary:" + path.substring(root.length() + 1);
        } else if (path.startsWith("/storage/")) {
            // A memory card: /storage/1234-ABCD/Music
            String rest = path.substring("/storage/".length());
            int slash = rest.indexOf('/');
            id = slash < 0 ? rest + ":" : rest.substring(0, slash) + ":" + rest.substring(slash + 1);
        } else {
            return false;
        }
        Uri uri = DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", id);
        Intent i = new Intent(Intent.ACTION_VIEW);
        i.setDataAndType(uri, DocumentsContract.Document.MIME_TYPE_DIR);
        return open(i);
    }

    static void pickImage() {
        onPageOr(
                a -> {
                    Intent i;
                    if (Build.VERSION.SDK_INT >= 33) {
                        i = new Intent(MediaStore.ACTION_PICK_IMAGES);
                    } else {
                        i = new Intent(Intent.ACTION_GET_CONTENT);
                        i.addCategory(Intent.CATEGORY_OPENABLE);
                    }
                    i.setType("image/*");
                    try {
                        a.startActivityForResult(i, MainActivity.PICK_IMAGE);
                    } catch (ActivityNotFoundException e) {
                        Native.picked(null);
                    }
                },
                () -> Native.picked(null));
    }

    private static void onPageOr(OnPage what, Runnable otherwise) {
        main.post(
                () -> {
                    if (activity != null) {
                        what.run(activity);
                    } else {
                        otherwise.run();
                    }
                });
    }

    // --- storage ---

    static boolean hasStorage() {
        if (Build.VERSION.SDK_INT >= 30) {
            return Environment.isExternalStorageManager();
        }
        return app.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE)
                == PackageManager.PERMISSION_GRANTED;
    }

    static void askStorage() {
        onPage(
                a -> {
                    if (Build.VERSION.SDK_INT < 30) {
                        a.askStorage();
                        return;
                    }
                    Uri us = Uri.parse("package:" + app.getPackageName());
                    try {
                        a.startActivity(
                                new Intent(
                                        Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, us));
                    } catch (ActivityNotFoundException e) {
                        open(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                    }
                });
    }

    /** Once refused for good, Android no longer asks; its settings page can still allow it. */
    static void storageRefused(Activity a) {
        if (!a.shouldShowRequestPermissionRationale(Manifest.permission.WRITE_EXTERNAL_STORAGE)) {
            open(
                    new Intent(
                            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.parse("package:" + app.getPackageName())));
        }
    }

    /** Memory cards and USB drives, a path per line. */
    static String cards() {
        StringBuilder out = new StringBuilder();
        for (StorageVolume v : app.getSystemService(StorageManager.class).getStorageVolumes()) {
            if (v.isPrimary() || !Environment.MEDIA_MOUNTED.equals(v.getState())) {
                continue;
            }
            String path = null;
            if (Build.VERSION.SDK_INT >= 30) {
                File d = v.getDirectory();
                path = d == null ? null : d.getAbsolutePath();
            } else {
                try {
                    Method m = StorageVolume.class.getMethod("getPath");
                    path = (String) m.invoke(v);
                } catch (ReflectiveOperationException e) {
                    Log.i(TAG, "No path for " + v);
                }
            }
            if (path != null) {
                out.append(path).append('\n');
            }
        }
        return out.toString();
    }

    // --- playback ---

    static void track(String title, String artist, String album, String cover, long millis) {
        main.post(() -> Controls.get().track(title, artist, album, cover, millis));
    }

    /** `state`: 0 stopped, 1 playing, 2 paused. */
    static void playback(int state, long position) {
        main.post(() -> Controls.get().playback(state, position));
    }

    /** What to say while downloading or importing, or an empty string when that is over. */
    static void work(String text) {
        main.post(() -> Controls.get().work(text));
    }
}
