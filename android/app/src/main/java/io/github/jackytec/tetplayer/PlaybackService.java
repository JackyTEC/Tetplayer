package io.github.jackytec.tetplayer;

import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;
import android.util.Log;
import android.view.KeyEvent;

/**
 * Keeps Tetplayer running while it plays or downloads, also with the screen
 * off. It does nothing itself: {@link Controls} decides, Rust plays.
 */
public final class PlaybackService extends Service {
    static final String PLAY = "play";
    static final String PAUSE = "pause";
    static final String NEXT = "next";
    static final String PREVIOUS = "previous";
    static final String STOP = "stop";

    private static PlaybackService instance;

    static boolean running() {
        return instance != null;
    }

    static void refresh() {
        if (instance != null) {
            instance.show();
        }
    }

    /** Ends the service, with or without its notification. */
    static void end(boolean remove) {
        if (instance != null) {
            instance.stopForeground(remove ? STOP_FOREGROUND_REMOVE : STOP_FOREGROUND_DETACH);
            instance.stopSelf();
            instance = null;
        }
    }

    static void stopNow() {
        end(true);
    }

    private void show() {
        int want =
                Controls.get().playing()
                        ? ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
                        : ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC;
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(Controls.ID, Controls.get().notification(), want);
            } else {
                startForeground(Controls.ID, Controls.get().notification());
            }
        } catch (RuntimeException e) {
            Log.w("tetplayer", "Could not stay in the foreground as " + want, e);
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        instance = this;
        String action = intent == null ? null : intent.getAction();
        // Android expects this within seconds of every start.
        show();
        if (action != null) {
            switch (action) {
                case PLAY:
                    Native.media(Native.MEDIA_PLAY, 0);
                    break;
                case PAUSE:
                    Native.media(Native.MEDIA_PAUSE, 0);
                    break;
                case NEXT:
                    Native.media(Native.MEDIA_NEXT, 0);
                    break;
                case PREVIOUS:
                    Native.media(Native.MEDIA_PREVIOUS, 0);
                    break;
                case STOP:
                    Native.media(Native.MEDIA_STOP, 0);
                    break;
                case Intent.ACTION_MEDIA_BUTTON:
                    button(intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT));
                    break;
                default:
                    break;
            }
        }
        // If that did not start anything, do not linger.
        Shell.main.postDelayed(
                () -> {
                    if (instance == this && !Controls.get().busy()) {
                        end(true);
                    }
                },
                5_000);
        return START_NOT_STICKY;
    }

    /** A headset button, when no session was there to take it. */
    private static void button(KeyEvent e) {
        if (e == null || e.getAction() != KeyEvent.ACTION_DOWN) {
            return;
        }
        switch (e.getKeyCode()) {
            case KeyEvent.KEYCODE_MEDIA_PLAY:
                Native.media(Native.MEDIA_PLAY, 0);
                break;
            case KeyEvent.KEYCODE_MEDIA_PAUSE:
                Native.media(Native.MEDIA_PAUSE, 0);
                break;
            case KeyEvent.KEYCODE_MEDIA_NEXT:
                Native.media(Native.MEDIA_NEXT, 0);
                break;
            case KeyEvent.KEYCODE_MEDIA_PREVIOUS:
                Native.media(Native.MEDIA_PREVIOUS, 0);
                break;
            case KeyEvent.KEYCODE_MEDIA_STOP:
                Native.media(Native.MEDIA_STOP, 0);
                break;
            default:
                Native.media(Native.MEDIA_TOGGLE, 0);
                break;
        }
    }

    /** Android 15 lets a download run for six hours a day in the background. */
    @Override
    public void onTimeout(int startId, int fgsType) {
        end(!Controls.get().playing());
    }

    /** The app was swiped away from the recent apps. Music carries on. */
    @Override
    public void onTaskRemoved(Intent root) {
        Native.visible(false);
    }

    @Override
    public void onDestroy() {
        if (instance == this) {
            instance = null;
        }
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
