package io.github.jackytec.tetplayer;

import android.app.Application;
import android.content.pm.PackageInfo;
import android.os.Environment;

/** Starts Rust with the process, so the player also works with no page open. */
public final class TetplayerApp extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        Shell.init(this);
        String build = "0";
        try {
            PackageInfo p = getPackageManager().getPackageInfo(getPackageName(), 0);
            build = p.versionName + "-" + p.lastUpdateTime;
        } catch (Exception e) {
            // Only used to notice updates.
        }
        Native.start(
                Shell.class,
                getFilesDir().getAbsolutePath(),
                getCacheDir().getAbsolutePath(),
                getApplicationInfo().nativeLibraryDir,
                Environment.getExternalStorageDirectory().getAbsolutePath(),
                getApplicationInfo().sourceDir,
                build,
                Shell.hasStorage());
    }
}
