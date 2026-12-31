package io.github.jackytec.tetplayer;

import android.app.ForegroundServiceStartNotAllowedException;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.PowerManager;
import android.os.SystemClock;
import android.util.Log;

/**
 * The phone's media controls: lock screen, notification shade, headset
 * buttons, Bluetooth, watches and cars. Also asks other apps to be quiet and
 * keeps the phone awake enough to play with the screen off. Main thread only.
 */
final class Controls {
    private static final String TAG = "tetplayer";
    private static final String CHANNEL = "playback";
    private static final String WORK_CHANNEL = "work";
    static final int ID = 1;

    /** How long a paused song keeps its place among the running apps. */
    private static final long PAUSED_GRACE = 10 * 60_000;

    private static Controls instance;

    private final Context c = Shell.app;
    private final MediaSession session;
    private final AudioManager audio;
    private final AudioFocusRequest focus;
    private final PowerManager.WakeLock wake;
    private final NotificationManager notes;

    private String title = "";
    private String artist = "";
    private String album = "";
    private String coverPath = "";
    private Bitmap cover;
    private long length;
    /** 0 stopped, 1 playing, 2 paused. */
    private int state;

    private long position;
    private String work = "";
    private boolean focused;
    /** Paused because another app needed the sound for a moment. */
    private boolean resumeAfter;

    private boolean asked;
    private final Runnable letGo = this::letGo;

    private final BroadcastReceiver unplugged =
            new BroadcastReceiver() {
                @Override
                public void onReceive(Context context, Intent intent) {
                    resumeAfter = false;
                    Native.media(Native.MEDIA_PAUSE, 0);
                }
            };

    static Controls get() {
        if (instance == null) {
            instance = new Controls();
        }
        return instance;
    }

    private Controls() {
        audio = c.getSystemService(AudioManager.class);
        notes = c.getSystemService(NotificationManager.class);
        for (String id : new String[] {CHANNEL, WORK_CHANNEL}) {
            int name = id.equals(CHANNEL) ? R.string.channel_playback : R.string.channel_work;
            NotificationChannel ch =
                    new NotificationChannel(
                            id, c.getString(name), NotificationManager.IMPORTANCE_LOW);
            ch.setShowBadge(false);
            ch.setLockscreenVisibility(Notification.VISIBILITY_PUBLIC);
            notes.createNotificationChannel(ch);
        }
        wake =
                c.getSystemService(PowerManager.class)
                        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tetplayer:playback");
        wake.setReferenceCounted(false);

        AudioAttributes music =
                new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build();
        focus =
                new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                        .setAudioAttributes(music)
                        .setOnAudioFocusChangeListener(this::focusChanged, Shell.main)
                        .build();

        session = new MediaSession(c, "Tetplayer");
        session.setPlaybackToLocal(music);
        session.setSessionActivity(openApp());
        // Lets a headset button start the app again after Android ended it.
        Intent button = new Intent(Intent.ACTION_MEDIA_BUTTON).setClass(c, PlaybackService.class);
        session.setMediaButtonReceiver(
                PendingIntent.getForegroundService(c, 1, button, PendingIntent.FLAG_MUTABLE));
        session.setCallback(
                new MediaSession.Callback() {
                    @Override
                    public void onPlay() {
                        Native.media(Native.MEDIA_PLAY, 0);
                    }

                    @Override
                    public void onPause() {
                        resumeAfter = false;
                        Native.media(Native.MEDIA_PAUSE, 0);
                    }

                    @Override
                    public void onSkipToNext() {
                        Native.media(Native.MEDIA_NEXT, 0);
                    }

                    @Override
                    public void onSkipToPrevious() {
                        Native.media(Native.MEDIA_PREVIOUS, 0);
                    }

                    @Override
                    public void onStop() {
                        resumeAfter = false;
                        Native.media(Native.MEDIA_STOP, 0);
                    }

                    @Override
                    public void onSeekTo(long to) {
                        Native.media(Native.MEDIA_SEEK_TO, to);
                    }

                    @Override
                    public void onFastForward() {
                        Native.media(Native.MEDIA_SEEK_BY, 10_000);
                    }

                    @Override
                    public void onRewind() {
                        Native.media(Native.MEDIA_SEEK_BY, -10_000);
                    }
                },
                Shell.main);
    }

    MediaSession session() {
        return session;
    }

    // --- from Rust ---

    void track(String title, String artist, String album, String cover, long millis) {
        this.title = title;
        this.artist = artist;
        this.album = album;
        length = millis;
        if (!cover.equals(coverPath)) {
            coverPath = cover;
            this.cover = null;
            loadCover(cover);
        }
        sendMetadata();
        if (state != 0) {
            show();
        }
    }

    void playback(int now, long at) {
        boolean started = now == 1 && state != 1;
        state = now;
        position = at;
        sendState();
        Shell.main.removeCallbacks(letGo);
        if (now == 1) {
            if (started) {
                resumeAfter = false;
                c.registerReceiver(
                        unplugged, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
                listening = true;
                if (!focused) {
                    int r = audio.requestAudioFocus(focus);
                    focused = r == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
                    if (!focused) {
                        // In a call, for one.
                        Native.media(Native.MEDIA_PAUSE, 0);
                    }
                }
                if (!asked && Shell.activity != null) {
                    asked = true;
                    Shell.activity.askNotifications();
                }
            }
            session.setActive(true);
            show();
        } else {
            stopListening();
            if (now == 0) {
                letGo();
            } else {
                show();
                Shell.main.postDelayed(letGo, PAUSED_GRACE);
            }
        }
        holdAwake();
    }

    private boolean listening;

    private void stopListening() {
        if (listening) {
            listening = false;
            c.unregisterReceiver(unplugged);
        }
    }

    void work(String text) {
        if (text.equals(work)) {
            return;
        }
        work = text;
        holdAwake();
        if (state != 0) {
            return; // The player's notification is already there.
        }
        if (text.isEmpty()) {
            letGo();
        } else {
            show();
        }
    }

    // --- sound ---

    private void focusChanged(int change) {
        switch (change) {
            case AudioManager.AUDIOFOCUS_GAIN:
                focused = true;
                if (resumeAfter) {
                    resumeAfter = false;
                    Native.media(Native.MEDIA_PLAY, 0);
                }
                break;
            case AudioManager.AUDIOFOCUS_LOSS:
                focused = false;
                resumeAfter = false;
                Native.media(Native.MEDIA_PAUSE, 0);
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                focused = false;
                if (state == 1) {
                    resumeAfter = true;
                    Native.media(Native.MEDIA_PAUSE, 0);
                }
                break;
            default:
                // Android turns us down by itself while something else speaks.
                break;
        }
    }

    private void holdAwake() {
        if (state == 1 || !work.isEmpty()) {
            // Renewed with every change of song; the limit is only for a bug.
            wake.acquire(6 * 60 * 60_000L);
        } else if (wake.isHeld()) {
            wake.release();
        }
    }

    // --- to Android ---

    private void loadCover(String path) {
        if (path.isEmpty()) {
            return;
        }
        new Thread(
                        () -> {
                            BitmapFactory.Options o = new BitmapFactory.Options();
                            o.inJustDecodeBounds = true;
                            BitmapFactory.decodeFile(path, o);
                            int side = Math.max(o.outWidth, o.outHeight);
                            o.inJustDecodeBounds = false;
                            o.inSampleSize = Math.max(1, side / 640);
                            Bitmap b = BitmapFactory.decodeFile(path, o);
                            Shell.main.post(
                                    () -> {
                                        if (b != null && path.equals(coverPath)) {
                                            cover = b;
                                            sendMetadata();
                                            if (state != 0) {
                                                show();
                                            }
                                        }
                                    });
                        },
                        "cover")
                .start();
    }

    private void sendMetadata() {
        MediaMetadata.Builder m =
                new MediaMetadata.Builder()
                        .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                        .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                        .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
                        .putLong(MediaMetadata.METADATA_KEY_DURATION, length);
        if (cover != null) {
            m.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover);
        }
        session.setMetadata(m.build());
    }

    private void sendState() {
        int s =
                state == 1
                        ? PlaybackState.STATE_PLAYING
                        : state == 2 ? PlaybackState.STATE_PAUSED : PlaybackState.STATE_STOPPED;
        session.setPlaybackState(
                new PlaybackState.Builder()
                        .setActions(
                                PlaybackState.ACTION_PLAY
                                        | PlaybackState.ACTION_PAUSE
                                        | PlaybackState.ACTION_PLAY_PAUSE
                                        | PlaybackState.ACTION_SKIP_TO_NEXT
                                        | PlaybackState.ACTION_SKIP_TO_PREVIOUS
                                        | PlaybackState.ACTION_SEEK_TO
                                        | PlaybackState.ACTION_FAST_FORWARD
                                        | PlaybackState.ACTION_REWIND
                                        | PlaybackState.ACTION_STOP)
                        .setState(s, position, state == 1 ? 1f : 0f, SystemClock.elapsedRealtime())
                        .build());
    }

    private PendingIntent openApp() {
        Intent i =
                new Intent(c, MainActivity.class)
                        .setAction(Intent.ACTION_MAIN)
                        .addCategory(Intent.CATEGORY_LAUNCHER)
                        .setFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        return PendingIntent.getActivity(c, 0, i, PendingIntent.FLAG_IMMUTABLE);
    }

    private Notification.Action action(int icon, int label, String what, int code) {
        Intent i = new Intent(c, PlaybackService.class).setAction(what);
        PendingIntent p =
                PendingIntent.getForegroundService(c, code, i, PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(
                        Icon.createWithResource(c, icon), c.getString(label), p)
                .build();
    }

    boolean busy() {
        return state != 0 || !work.isEmpty();
    }

    /** Playing keeps the app going; a download needs its own kind of service. */
    boolean playing() {
        return state != 0;
    }

    Notification notification() {
        if (state == 0) {
            return new Notification.Builder(c, WORK_CHANNEL)
                    .setSmallIcon(R.drawable.ic_notification)
                    .setContentTitle(work.isEmpty() ? "Tetplayer" : work)
                    .setContentIntent(openApp())
                    .setOngoing(true)
                    .build();
        }
        boolean on = state == 1;
        Notification.Builder b =
                new Notification.Builder(c, CHANNEL)
                        .setSmallIcon(R.drawable.ic_notification)
                        .setContentTitle(title)
                        .setContentText(artist)
                        .setSubText(album)
                        .setContentIntent(openApp())
                        .setVisibility(Notification.VISIBILITY_PUBLIC)
                        .setCategory(Notification.CATEGORY_TRANSPORT)
                        .setShowWhen(false)
                        .setOngoing(on)
                        .setDeleteIntent(
                                PendingIntent.getService(
                                        c,
                                        9,
                                        new Intent(c, PlaybackService.class)
                                                .setAction(PlaybackService.STOP),
                                        PendingIntent.FLAG_IMMUTABLE))
                        .addAction(
                                action(
                                        R.drawable.ic_previous,
                                        R.string.previous,
                                        PlaybackService.PREVIOUS,
                                        2))
                        .addAction(
                                on
                                        ? action(
                                                R.drawable.ic_pause,
                                                R.string.pause,
                                                PlaybackService.PAUSE,
                                                3)
                                        : action(
                                                R.drawable.ic_play,
                                                R.string.play,
                                                PlaybackService.PLAY,
                                                4))
                        .addAction(
                                action(R.drawable.ic_next, R.string.next, PlaybackService.NEXT, 5))
                        .setStyle(
                                new Notification.MediaStyle()
                                        .setMediaSession(session.getSessionToken())
                                        .setShowActionsInCompactView(0, 1, 2));
        if (cover != null) {
            b.setLargeIcon(cover);
        }
        if (Build.VERSION.SDK_INT >= 31) {
            b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
        return b.build();
    }

    private void show() {
        if (PlaybackService.running()) {
            PlaybackService.refresh();
            return;
        }
        if (state == 2) {
            // Paused for so long that the service ended: only the notification.
            notes.notify(ID, notification());
            return;
        }
        try {
            c.startForegroundService(new Intent(c, PlaybackService.class));
        } catch (IllegalStateException e) {
            // Android 12+ refuses this from the background in rare cases.
            boolean known =
                    Build.VERSION.SDK_INT >= 31
                            && e instanceof ForegroundServiceStartNotAllowedException;
            Log.w(TAG, "Playing without a service" + (known ? "" : " (unexpected)"), e);
        }
    }

    /** Nothing plays or downloads: Android may end the app when it needs the room. */
    private void letGo() {
        Shell.main.removeCallbacks(letGo);
        if (state == 1) {
            return;
        }
        if (focused) {
            audio.abandonAudioFocusRequest(focus);
            focused = false;
        }
        if (!work.isEmpty()) {
            show();
            return;
        }
        PlaybackService.end(state == 0);
        if (state == 0) {
            session.setActive(false);
            notes.cancel(ID);
        }
    }
}
