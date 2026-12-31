package io.github.jackytec.tetplayer;

import android.annotation.SuppressLint;
import android.content.Context;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

/** The surface Rust draws on. Passes on touches, keys and typed text. */
@SuppressLint("ViewConstructor")
final class Screen extends SurfaceView implements SurfaceHolder.Callback {
    /** Text the keyboard has not settled on yet. */
    private String composing = "";

    private boolean typing;
    private int width;
    private int height;

    Screen(Context context) {
        super(context);
        setFocusable(true);
        setFocusableInTouchMode(true);
        requestFocus();
        getHolder().addCallback(this);
    }

    // --- surface ---

    @Override
    public void surfaceCreated(SurfaceHolder holder) {}

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int w, int h) {
        width = w;
        height = h;
        sendSize();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        width = 0;
        Native.surfaceGone();
    }

    void sendSize() {
        if (width > 0 && height > 0 && getHolder().getSurface().isValid()) {
            // The size of text people chose in the phone's settings counts.
            float density = getResources().getDisplayMetrics().density;
            float font = getResources().getConfiguration().fontScale;
            Native.surface(getHolder().getSurface(), width, height, density * font);
        }
    }

    // --- touch and mouse ---

    @Override
    @SuppressLint("ClickableViewAccessibility")
    public boolean onTouchEvent(MotionEvent e) {
        int i = e.getActionIndex();
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                endComposing();
                send(0, e, i);
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                send(0, e, i);
                break;
            case MotionEvent.ACTION_MOVE:
                for (int p = 0; p < e.getPointerCount(); p++) {
                    send(1, e, p);
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                send(2, e, i);
                break;
            case MotionEvent.ACTION_CANCEL:
                for (int p = 0; p < e.getPointerCount(); p++) {
                    send(3, e, p);
                }
                break;
            default:
                break;
        }
        return true;
    }

    private static void send(int phase, MotionEvent e, int i) {
        int id = e.getPointerId(i);
        Native.touch(phase, id, e.getX(i), e.getY(i), id == 0);
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent e) {
        if (e.getActionMasked() == MotionEvent.ACTION_SCROLL) {
            Native.scroll(
                    e.getX(),
                    e.getY(),
                    e.getAxisValue(MotionEvent.AXIS_HSCROLL),
                    e.getAxisValue(MotionEvent.AXIS_VSCROLL));
            return true;
        }
        return super.onGenericMotionEvent(e);
    }

    // --- keys ---

    private static boolean ours(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_BACK:
            case KeyEvent.KEYCODE_HOME:
            case KeyEvent.KEYCODE_VOLUME_UP:
            case KeyEvent.KEYCODE_VOLUME_DOWN:
            case KeyEvent.KEYCODE_VOLUME_MUTE:
            case KeyEvent.KEYCODE_POWER:
            // These reach the media session.
            case KeyEvent.KEYCODE_MEDIA_PLAY:
            case KeyEvent.KEYCODE_MEDIA_PAUSE:
            case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE:
            case KeyEvent.KEYCODE_MEDIA_STOP:
            case KeyEvent.KEYCODE_MEDIA_NEXT:
            case KeyEvent.KEYCODE_MEDIA_PREVIOUS:
            case KeyEvent.KEYCODE_MEDIA_REWIND:
            case KeyEvent.KEYCODE_MEDIA_FAST_FORWARD:
            case KeyEvent.KEYCODE_MEDIA_RECORD:
            case KeyEvent.KEYCODE_HEADSETHOOK:
            case KeyEvent.KEYCODE_MUTE:
                return false;
            default:
                return true;
        }
    }

    /** Set in a character that waits for the next one, like an accent. */
    private static final int DEAD_KEY = android.view.KeyCharacterMap.COMBINING_ACCENT;

    private boolean key(KeyEvent e, boolean down) {
        int code = e.getKeyCode();
        if (!ours(code)) {
            return false;
        }
        Native.key(code, down, e.getRepeatCount(), e.getMetaState());
        int c = e.getUnicodeChar();
        if (down && c >= 32 && c != 127 && (c & DEAD_KEY) == 0 && !e.isCtrlPressed()) {
            Native.commit(new String(Character.toChars(c)));
        }
        return true;
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        return key(e, true) || super.onKeyDown(code, e);
    }

    @Override
    public boolean onKeyUp(int code, KeyEvent e) {
        return key(e, false) || super.onKeyUp(code, e);
    }

    @Override
    @SuppressWarnings("deprecation")
    public boolean onKeyMultiple(int code, int count, KeyEvent e) {
        if (code == KeyEvent.KEYCODE_UNKNOWN && e.getCharacters() != null) {
            Native.commit(e.getCharacters());
            return true;
        }
        return super.onKeyMultiple(code, count, e);
    }

    // --- the keyboard ---

    /** Opens the keyboard for a text box, or closes it. */
    void keyboard(boolean show) {
        InputMethodManager m = getContext().getSystemService(InputMethodManager.class);
        composing = "";
        typing = show;
        if (show) {
            requestFocus();
            m.restartInput(this);
            m.showSoftInput(this, 0);
        } else {
            m.hideSoftInputFromWindow(getWindowToken(), 0);
            m.restartInput(this);
        }
    }

    /** Settles on what was typed so far, because the text box is being left. */
    private void endComposing() {
        if (!composing.isEmpty()) {
            Native.commit(composing);
            composing = "";
            getContext().getSystemService(InputMethodManager.class).restartInput(this);
        }
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return typing;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        if (!typing) {
            return null;
        }
        info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        info.imeOptions =
                EditorInfo.IME_ACTION_DONE
                        | EditorInfo.IME_FLAG_NO_FULLSCREEN
                        | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        info.initialSelStart = 0;
        info.initialSelEnd = 0;
        return new Typing();
    }

    /**
     * What the keyboard talks to. The text itself is kept by Rust, so the
     * keyboard is only told that there is nothing around the cursor.
     */
    private final class Typing extends BaseInputConnection {
        Typing() {
            super(Screen.this, false);
        }

        @Override
        public boolean setComposingText(CharSequence text, int cursor) {
            String now = text.toString();
            if (!now.isEmpty() || !composing.isEmpty()) {
                composing = now;
                Native.compose(now);
            }
            return true;
        }

        @Override
        public boolean setComposingRegion(int start, int end) {
            return true;
        }

        @Override
        public boolean finishComposingText() {
            if (!composing.isEmpty()) {
                Native.commit(composing);
                composing = "";
            }
            return true;
        }

        @Override
        public boolean commitText(CharSequence text, int cursor) {
            composing = "";
            if (text.toString().equals("\n")) {
                press(KeyEvent.KEYCODE_ENTER);
            } else {
                Native.commit(text.toString());
            }
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            finishComposingText();
            for (int i = 0; i < Math.min(before, 200); i++) {
                press(KeyEvent.KEYCODE_DEL);
            }
            for (int i = 0; i < Math.min(after, 200); i++) {
                press(KeyEvent.KEYCODE_FORWARD_DEL);
            }
            return true;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return deleteSurroundingText(before, after);
        }

        @Override
        public boolean sendKeyEvent(KeyEvent e) {
            if (e.getAction() == KeyEvent.ACTION_MULTIPLE) {
                return onKeyMultiple(e.getKeyCode(), e.getRepeatCount(), e);
            }
            if (e.getKeyCode() == KeyEvent.KEYCODE_BACK) {
                return super.sendKeyEvent(e);
            }
            finishComposingText();
            key(e, e.getAction() == KeyEvent.ACTION_DOWN);
            return true;
        }

        @Override
        public boolean performEditorAction(int action) {
            finishComposingText();
            press(KeyEvent.KEYCODE_ENTER);
            return true;
        }

        private void press(int code) {
            Native.key(code, true, 0, 0);
            Native.key(code, false, 0, 0);
        }
    }
}
