package io.github.jackytec.tetplayer;

import android.view.Surface;

/** What Android tells the Rust side, which is all of the app. See src/android/. */
final class Native {
    static {
        System.loadLibrary("tetplayer_app");
    }

    // The same numbers as in src/android/jni.rs.
    static final int MEDIA_PLAY = 0;
    static final int MEDIA_PAUSE = 1;
    static final int MEDIA_TOGGLE = 2;
    static final int MEDIA_NEXT = 3;
    static final int MEDIA_PREVIOUS = 4;
    static final int MEDIA_STOP = 5;
    static final int MEDIA_SEEK_TO = 6;
    static final int MEDIA_SEEK_BY = 7;

    private Native() {}

    /** Starts the app. Folders: private data, cache, native programs, shared storage. */
    static native void start(
            Class<?> shell,
            String data,
            String cache,
            String programs,
            String storage,
            String apk,
            String build,
            boolean storageAccess);

    static native void surface(Surface surface, int width, int height, float scale);

    /** Returns once nothing draws on the surface any more. */
    static native void surfaceGone();

    static native void visible(boolean visible);

    /** What the system's bars, cut-outs and keyboard cover, in pixels. */
    static native void insets(int top, int bottom, int left, int right, int keyboard);

    static native void touch(int phase, int id, float x, float y, boolean first);

    static native void scroll(float x, float y, float dx, float dy);

    /** Text the keyboard is still working on; empty when it was taken back. */
    static native void compose(String text);

    static native void commit(String text);

    static native void key(int code, boolean down, int repeat, int meta);

    static native void back();

    static native void media(int what, long millis);

    /** A link shared with the app. */
    static native void link(String text);

    /** Music opened with or shared with the app: a path per line. */
    static native void files(String paths);

    /** The picture that was picked, or null. */
    static native void picked(String path);

    static native void storage(boolean access);
}
