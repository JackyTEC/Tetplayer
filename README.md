# Tetplayer

A free music player for the music files you already have, for Windows, Linux
and Android. It works like the library part of Apple Music: import files or
folders, browse by album, artist or song, make playlists, and see detailed
stats for every file.

It is a native Rust app with no browser engine inside. It only redraws when
something changes, decodes audio ahead of the sound card, and keeps covers
and fonts small in memory.

![Albums view](docs/screenshots/albums.png)

## Features

- **Library**: albums, artists, songs, recently added, liked and most
  played; playlists, a play queue and search. Import files, folders or drag
  and drop, and choose whether files stay where they are or are copied or
  moved into the Tetplayer folder, sorted by album.
- **Your files keep their details**: edits, covers and album changes are
  written into the music files, along with the date added and the source
  link. Play counts, likes and playlists stay in Tetplayer.
- **Song details**: codec, bitrate, sample rate and a quality tier for every
  file, plus an audio check that finds fake lossless files and clipping.
- **Downloads from links**: paste a YouTube link to download the audio with
  its details and cover. yt-dlp and Deno are set up for you.
- **Missing details** are filled in from file names, yt-dlp files,
  MusicBrainz and Cover Art Archive.
- **Playback**: MP3, FLAC, AAC/M4A, ALAC, Vorbis, Opus, WAV and AIFF;
  shuffle, repeat, ReplayGain, media keys and the Windows media overlay (MPRIS
  on Linux).
- **On Android**: everything above in an interface made for phones, with
  controls in the notification, on the lock screen and on headsets. Music goes
  on with the screen off.
- **Make it yours**: light and dark themes, any highlight colour, top bar
  patterns, a choice of fonts, all text in editable locale files, and Lua
  plugins.

![Song details](docs/screenshots/song-details.png)

## Getting it

There are no releases yet. Every push builds Windows, Linux and Android packages
with GitHub Actions; download them from a run's *Artifacts*. To build it yourself
you need [Rust](https://rustup.rs) 1.89 or newer:

```sh
cargo build --release
```

Windows also needs Microsoft's C++ build tools, and Linux the ALSA headers.
The [wiki](https://github.com/JackyTEC/Tetplayer/wiki/Building-from-source)
has the exact commands. For Android, see
[docs/ANDROID.md](docs/ANDROID.md).

## Documentation

The [wiki](https://github.com/JackyTEC/Tetplayer/wiki) explains how
everything works: importing and album folders, which tags are written,
downloads and fixing errors, quality tiers and the audio check, playback and
play counts, appearance settings, the code's architecture, the plugin API and
translating.

## Licence

Tetplayer is MIT licensed. See [LICENSE](LICENSE). It is built on
open-source libraries with permissive licences plus
[Symphonia](https://github.com/pdeljanov/Symphonia) under MPL-2.0; see
[THIRD-PARTY.md](THIRD-PARTY.md). yt-dlp, Deno and ffmpeg are separate
programs that Tetplayer runs; they are not part of it. The Android package
brings ffmpeg, Python and QuickJS along.

Only download things you have the right to keep.
