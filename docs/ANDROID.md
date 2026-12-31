# Tetplayer on Android

The Android app is the same Rust program as the desktop one, with a second
interface made for phones. Library, tags, player logic, downloads, plugins,
themes and texts are shared; only the pages (`src/mobile/`) and what the
system needs (`src/android/`) are separate.

It needs Android 8.0 or newer on a 64-bit phone. The same package also runs
in emulators on a PC.

## Installing

Get `tetplayer-android.apk` from the *Artifacts* of a run under *Actions* on
GitHub, or build it (below).

- **On a phone:** open the file and allow your browser or file manager to
  install apps when Android asks.
- **In the Android Studio emulator:** start a virtual phone and drag the file
  onto its window.
- **With adb:** `adb install -r tetplayer-android.apk`

To put some music on an emulator, drag the files onto its window; they land
in *Download*. Then open Tetplayer, choose *Import*, allow access to files and
pick that folder.

## What is different from the desktop version

| Desktop | Phone |
|---|---|
| Sidebar, tables, right-click menus | Tabs at the bottom, lists, a menu behind the three dots |
| Hover and Ctrl/Shift to select | Hold a song to start selecting |
| Dropping files on the window | *Open with* and *Share* from other apps |
| System file dialogs | A folder browser inside the app |
| Media keys, SMTC, MPRIS | Notification and lock screen controls, headset buttons |
| Deno runs the scripts yt-dlp needs | QuickJS does |
| Programs are found or downloaded | Python, ffmpeg and QuickJS come with the app; yt-dlp is downloaded |

The queue and the place in the song are kept when Android closes the app, so
you can go on where you stopped.

Android asks for *All files access* because Tetplayer plays music where it
is and saves details into the files themselves, which the narrower audio
permission does not allow. Without it you can still look around the app, but
not import.

## Building

You need Rust, Java 17 or newer, the Android SDK with platform 35, the NDK
(28 is known to work), and `cmake`, `ninja`, `make`, `nasm` and `pkg-config`.
The scripts are for Linux; on Windows use WSL.

```sh
export ANDROID_HOME=...      # the SDK
export ANDROID_NDK_HOME=...  # the NDK
android/build.sh             # or: android/build.sh x86_64
```

The result is `android/app/build/outputs/apk/release/app-release.apk`. The
first build also makes the bundled programs (`android/build-tools.sh`), which
takes a few minutes. Everything that script downloads is checked against
fixed checksums.

To work on the phone interface you need none of that:

```sh
cargo run --release -- --phone          # or --phone=360x800
```

opens the phone layout in a window on your computer.

### Signing

Android installs an update only if it is signed with the same key as the
version before. `android/app/development.keystore` is a public key for trying
things out: anyone can sign with it. For real releases make your own, keep it
out of git, and set `TETPLAYER_KEYSTORE`, `TETPLAYER_KEYSTORE_PASSWORD` and
`TETPLAYER_KEY_ALIAS` when building.

## How it works

```
android/
  build.sh            everything, from source to package
  build-tools.sh      Python, ffmpeg and QuickJS
  tools/python3.c     starts the bundled Python
  app/src/main/java/  the shell: only what Android has no other way for
    TetplayerApp      loads the Rust library when the process starts
    MainActivity      the window, permissions, files and links from others
    Screen            the surface: touches, keys and the keyboard
    Shell             what Rust asks for: opening links, haptics, keyboard
    Files             finding storage, handing files to other apps
    Controls          media session, notification, audio focus, wake lock
    PlaybackService   keeps the app alive while playing or downloading
    Native            the functions on the Rust side
src/android/
  mod.rs              the thread that owns `App`, and its loop
  jni.rs              between Java and Rust
  gl.rs               OpenGL ES through EGL
  audio.rs            sound output through AAudio
  media.rs            tells Controls what is playing
  platform.rs         the few system calls that differ
  setup.rs            unpacks bundled files, prepares Python
```

One thread owns `App` for as long as the process lives. Java never touches
the app's state; it sends messages to that thread. While the page is visible
the thread draws when something changed. When it is hidden, or the screen is
off, it runs `App::logic` only: no drawing, just picking the next song and
saving play counts. It sleeps until `App::next_run` in between.

Playing with the screen off rests on three things: `PlaybackService` is a
foreground service, so Android leaves the process running; `Controls` holds a
wake lock while something plays, so the processor does too; and AAudio calls
back for sound on its own thread. The wake lock is given back when playback
stops, and the service ends ten minutes after pausing.

Programs have to be in the package's library folder under names like
`libffmpeg.so`, because that is the only place Android lets an app run them
from. `setup.rs` links them under their usual names.
