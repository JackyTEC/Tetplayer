package io.github.jackytec.tetplayer;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.window.OnBackInvokedDispatcher;
import java.util.ArrayList;
import java.util.List;

/** The window. Everything in it is drawn by Rust on a {@link Screen}. */
public final class MainActivity extends Activity {
    static final int PICK_IMAGE = 1;
    private static final int ASK_STORAGE = 2;
    private static final int ASK_NOTIFICATIONS = 3;

    Screen screen;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Shell.activity = this;
        if (Build.VERSION.SDK_INT >= 28) {
            // Draw next to a cut-out too; the insets say where it is.
            WindowManager.LayoutParams a = getWindow().getAttributes();
            a.layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(a);
        }
        screen = new Screen(this);
        setContentView(screen);
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        } else {
            screen.setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
        Shell.applyBars();
        screen.setOnApplyWindowInsetsListener(
                (v, i) -> {
                    sendInsets(i);
                    return i;
                });
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher()
                    .registerOnBackInvokedCallback(
                            OnBackInvokedDispatcher.PRIORITY_DEFAULT, Native::back);
        }
        if (saved == null) {
            open(getIntent());
        }
    }

    private static void sendInsets(WindowInsets i) {
        if (Build.VERSION.SDK_INT >= 30) {
            Insets bars =
                    i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            Insets keys = i.getInsets(WindowInsets.Type.ime());
            Native.insets(bars.top, bars.bottom, bars.left, bars.right, keys.bottom);
        } else {
            // Before Android 11 the keyboard is part of the bottom inset; the
            // stable inset is the navigation bar alone.
            int bottom = i.getSystemWindowInsetBottom();
            int bar = Math.min(bottom, i.getStableInsetBottom());
            Native.insets(
                    i.getSystemWindowInsetTop(),
                    bar,
                    i.getSystemWindowInsetLeft(),
                    i.getSystemWindowInsetRight(),
                    bottom > bar ? bottom : 0);
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        open(intent);
    }

    /** Music or a link from another app. */
    private void open(Intent intent) {
        if (intent == null || intent.getAction() == null) {
            return;
        }
        if ((intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) {
            return; // Opened from the recent apps; this was handled before.
        }
        List<Uri> uris = new ArrayList<>();
        switch (intent.getAction()) {
            case Intent.ACTION_VIEW:
                if (intent.getData() != null) {
                    uris.add(intent.getData());
                }
                break;
            case Intent.ACTION_SEND:
                Uri one = intent.getParcelableExtra(Intent.EXTRA_STREAM);
                if (one != null) {
                    uris.add(one);
                } else if (intent.getStringExtra(Intent.EXTRA_TEXT) != null) {
                    Native.link(intent.getStringExtra(Intent.EXTRA_TEXT));
                }
                break;
            case Intent.ACTION_SEND_MULTIPLE:
                ArrayList<Uri> many = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
                if (many != null) {
                    uris.addAll(many);
                }
                break;
            default:
                return;
        }
        if (!uris.isEmpty()) {
            Files.importAll(getApplicationContext(), uris);
        }
    }

    @Override
    protected void onStart() {
        super.onStart();
        Native.visible(true);
    }

    @Override
    protected void onResume() {
        super.onResume();
        // The answer to the storage question arrives by coming back here.
        Native.storage(Shell.hasStorage());
    }

    @Override
    protected void onStop() {
        Native.visible(false);
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        if (Shell.activity == this) {
            Shell.activity = null;
        }
        super.onDestroy();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        // Only called before Android 13.
        Native.back();
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        screen.sendSize();
    }

    void askStorage() {
        requestPermissions(
                new String[] {
                    android.Manifest.permission.READ_EXTERNAL_STORAGE,
                    android.Manifest.permission.WRITE_EXTERNAL_STORAGE
                },
                ASK_STORAGE);
    }

    /** Without this the controls still work, but Android 13+ may not show them. */
    void askNotifications() {
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                        != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(
                    new String[] {android.Manifest.permission.POST_NOTIFICATIONS},
                    ASK_NOTIFICATIONS);
        }
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        super.onRequestPermissionsResult(code, names, results);
        if (code == ASK_STORAGE) {
            Native.storage(Shell.hasStorage());
            if (results.length > 0 && !Shell.hasStorage()) {
                Shell.storageRefused(this);
            }
        }
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (code == PICK_IMAGE) {
            Uri uri = result == RESULT_OK && data != null ? data.getData() : null;
            Files.pickedImage(getApplicationContext(), uri);
        }
    }
}
