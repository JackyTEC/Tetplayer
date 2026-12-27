# Tetplayer

A free music player for the music files you already have. It works like the
library part of Apple Music: import files or folders, browse by album, artist
or song, make playlists, and see detailed stats for every file.

It is a native app written in Rust with no browser engine inside. The window
only redraws when something changes (four times a second while a song plays,
not at all when idle), covers are cached at the size they are shown, and large
fonts are memory-mapped instead of loaded.

![Albums view](docs/screenshots/albums.png)

## What it does

**Library**
- Import single files, whole folders, or drag and drop onto the window. Files
  stay where they are; nothing is copied or moved.
- Albums, artists, songs, recently added, liked songs and most played.
- Albums are built from tags. Songs without an album can be put into one
  (right-click, *Put in album*), and album details can be edited for every
  song at once.
- Playlists, a play queue with *Play next* and *Add to queue*, search across
  titles, artists, albums and genres.
- Edit any detail. Edits, covers, albums and details found online are
  written into the music files themselves, so a file you copy or share keeps
  them (this can be turned off in Settings). Play counts, likes and
  playlists are personal and stay in Tetplayer.
- Resizable sidebar; drag its right edge.
- Light and dark themes, any highlight colour, an optional pattern across the
  top bar (like Word and Outlook have), and a choice of the common fonts
  installed on your computer (Settings → Appearance).

**Playback**
- MP3, FLAC, AAC/M4A, ALAC, Ogg Vorbis, Opus (including YouTube `.webm`
  downloads), WAV and AIFF.
- Shuffle, repeat all, repeat one, seeking, volume and mute.
- Optional ReplayGain volume levelling.
- Windows media overlay, keyboard media keys, Bluetooth headset buttons and
  the lock screen (through System Media Transport Controls). On Linux the
  same through MPRIS, so GNOME, KDE, waybar and `playerctl` all work.
  Tetplayer only appears there while a song is playing, and for a minute
  after you pause it.

**Song details page**

Every song has a page with:

| Section | What is shown |
|---|---|
| Sound quality | A quality tier (see below) with a plain explanation, plus warnings from the audio check |
| Audio | Codec, container, lossless or lossy, bitrate (and the MP3 equivalent for Opus/AAC), sample rate, bit depth, channels, length, ReplayGain |
| Audio check | Real frequency range, peak and average level, dynamic range, clipped samples |
| Source | Where the file came from (YouTube, SoundCloud, Bandcamp, ...), a link to the original page, the uploader, the MusicBrainz entry |
| Where the details came from | For each field: the file's tags, the file name, a yt-dlp info file, MusicBrainz, YouTube, or you |
| File | Location, size, modification date, tag formats |
| Listening | Plays, skips, last played, total time listened, recent plays |

![Song details](docs/screenshots/song-details.png)

### Quality tiers

| Tier | Rule |
|---|---|
| Hi-Res Lossless | Lossless, and more than 16-bit or above 48 kHz |
| Lossless | Lossless at CD quality (16-bit, 44.1 or 48 kHz) |
| High | Lossy, about 256 kbps MP3 or better |
| Standard | Lossy, about 160 to 255 kbps MP3 |
| Low | Lossy, below about 160 kbps MP3 |

Opus and AAC sound better than MP3 at the same bitrate, so their bitrates
are scaled before comparing (Opus by 1.6, AAC and Vorbis by 1.33).

The **audio check** decodes the whole file and looks at what is really in it.
Lossy encoders cut off high frequencies at known points, so a FLAC that stops
at 16 kHz was made from a 128 kbps MP3, and a "320 kbps" MP3 that stops at
16 kHz was re-encoded from something worse. It also spots 24-bit files that
only contain 16 bits of data, stereo files where both channels are the same,
clipping, and heavily compressed masters.

### Filling in missing details

When a file has no tags, or only some, Tetplayer works out what it can:

1. **The file's tags** (ID3, Vorbis comments, MP4, APE, RIFF).
2. **yt-dlp sidecar files.** If `Song [id].info.json` sits next to the audio,
   the video title, channel, upload date and page link are read from it.
3. **The file name.** `Artist - Title [videoid].opus` and
   `03 - Title.flac` are both understood. A YouTube video id in square
   brackets becomes a link back to the video.
4. **Online lookups** (can be turned off in Settings):
   - YouTube's public oEmbed endpoint for the real video title and channel,
     and the video thumbnail as a last-resort cover.
   - [MusicBrainz](https://musicbrainz.org) for album, album artist, year,
     track number and genre.
   - [Cover Art Archive](https://coverartarchive.org) for album covers.

Online lookups only fill empty fields (or replace guesses taken from the
file name). Only the title, artist, album and video link are sent. Lookups
respect `HTTPS_PROXY` if you use a proxy.

### Downloading from a link

Paste a YouTube link anywhere in the app (Ctrl+V), or choose *Import* →
*Download from a link*. Tetplayer asks [yt-dlp](https://github.com/yt-dlp/yt-dlp)
for the video's details and shows what it found: title, artist (the channel
name, or YouTube Music's artist), album, year, track number, genre,
description, channel and link. Hover a field's name to see where its value
came from. If the link was opened from a playlist, such as a YouTube Music
album, the playlist's name and channel become the album and album artist, and
the video's place in it becomes the track number.

The cover starts as the video thumbnail, or use any picture of your own.
Press Adjust (or click the cover) to choose which square of it is used, or
keep the whole picture.

Everything you chose is written into the file itself: standard tags, the
front cover, and the video link and channel (as `PURL` and `UPLOADER`, the
names yt-dlp uses). Copy the file to another computer or player and the
details go with it.

### Album folders

Downloads are saved in your download folder (Music/Tetplayer unless you
change it), in a folder per album: `Music/Tetplayer/Northern Lines/...`.
When you change a song's album, by editing it, *Put in album* or an online
lookup, Tetplayer moves the file to the matching folder and removes the old
folder if it is now empty. Only songs inside the download folder are ever
moved; files anywhere else stay where they are. *Settings → Downloads → Sort
existing songs now* sorts songs that were downloaded before, and you can turn
album folders off there.

### Date added

Each song keeps the date it came into Tetplayer in the file, as
`DATE_ADDED` (for example `2026-12-22T07:12:00Z`). Whenever Tetplayer saves
details into a file, it writes this field too, so the date survives moving
the file or starting a new library. Files without it are dated by when they
were created on your computer. The date is on the song's details page and
drives Recently added.

- There is nothing to install for downloads. The first time you use a link,
  Tetplayer downloads the official yt-dlp build from GitHub into its data
  folder, and checks it for updates every few days. It uses its own copy
  even if another yt-dlp is installed: copies installed with pip are often
  old, lack the YouTube solver scripts and cannot update themselves. To use
  a particular copy instead, choose it in Settings → Downloads.
- YouTube downloads also need a JavaScript runtime, which yt-dlp uses to
  sign YouTube's download links (without one, YouTube refuses most downloads
  with error 403). There is nothing to install: release builds include
  [Deno](https://deno.com) in their `tools` folder, and otherwise Tetplayer
  downloads it by itself the first time you open a YouTube link. Node.js 22+
  is used instead if you already have it. If a download is still refused,
  Tetplayer updates yt-dlp and tries once more.
- With [ffmpeg](https://ffmpeg.org) installed, downloads can be Opus (the
  stream YouTube sends at its best quality) or MP3. Without ffmpeg, the M4A
  stream is saved unchanged. On Windows, Tetplayer can download ffmpeg for
  you; on Linux, install it with your package manager.
- A proxy for downloads and lookups can be set in Settings.

Only download things you have the right to keep.

Files you downloaded with yt-dlp yourself are understood too, especially if
you used:

```sh
yt-dlp -x --embed-metadata --embed-thumbnail --write-info-json URL
```

## Getting it

There are no prebuilt downloads yet. The GitHub Actions workflow in
`.github/workflows/build.yml` builds Windows and Linux packages on every
push; download them from the run's *Artifacts* section.

### Building

You need [Rust](https://rustup.rs) 1.89 or newer.

**Windows**: Rust needs Microsoft's C++ build tools for its linker. Install
both, then open a new terminal:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive"
winget install Rustlang.Rustup
cargo build --release
```

If `cargo` is not found after installing, close and reopen the terminal (or
the editor it runs in) so it picks up the new PATH. `link.exe not found`
means the C++ build tools are missing.

**Linux**: install the ALSA headers and a C compiler first.

```sh
# Debian, Ubuntu
sudo apt install build-essential pkg-config libasound2-dev
# Fedora
sudo dnf install gcc pkg-config alsa-lib-devel
# Arch
sudo pacman -S base-devel alsa-lib

cargo build --release
```

The program is `target/release/tetplayer` (`tetplayer.exe` on Windows).
Run it from the repository, or copy it together with the `locales`,
`themes` and `plugins` folders. Files or folders given on the command line
are imported, so it works with *Open with*.

A desktop entry for Linux is in `packaging/tetplayer.desktop`.

## Folders you can edit

| Folder | What it holds |
|---|---|
| `locales/` | All interface text, one TOML file per language. See [locales/README.md](locales/README.md). |
| `themes/` | Colour and size themes. Copy `dark.toml` to make your own. |
| `plugins/` | Lua plugins. See [docs/PLUGINS.md](docs/PLUGINS.md). |

Tetplayer looks for these folders next to the program first, then in the
current directory, then in the data folder.

Your library, settings and cover cache are stored in:

- Windows: `%APPDATA%\Tetplayer`
- Linux: `~/.local/share/tetplayer`

Set `TETPLAYER_DATA` to use a different folder (for a portable install, or
to test with a separate library).

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Space | Play or pause |
| Ctrl + Right / Left | Next / previous song |
| Ctrl + Up / Down | Volume up / down |
| Ctrl + F | Search |
| Alt + Left, mouse back button | Go back |
| Double-click a song | Play it, then the rest of the list |

## Plugins

Plugins are written in Lua 5.4 and can react to playback, control the
player, add commands to the sidebar, make web requests and fill in song
details during lookups. Two come with the app:

- **Listening log** writes every song you finish to a CSV file.
- **ListenBrainz** sends your listens to your
  [ListenBrainz](https://listenbrainz.org) profile once you give it a token.

A minimal plugin:

```lua
-- plugins/hello/plugin.lua (next to a plugin.toml with id and name)
local M = {}

function M.on_track_started(track)
  tet.log("Now playing " .. track.title .. " by " .. track.artist)
end

return M
```

The full API is in [docs/PLUGINS.md](docs/PLUGINS.md).

## Working on the code

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how the pieces fit
together and where to start for common changes: a new view, a new metadata
source, a new codec. [CONTRIBUTING.md](CONTRIBUTING.md) has the ground rules.

`tetplayer --inspect FILE...` prints everything the app reads from a file
and runs the audio check, without opening a window.

## Licence

Tetplayer is MIT licensed. See [LICENSE](LICENSE).

It is built on open-source libraries with permissive licences (MIT, Apache-2.0,
BSD, ISC, Zlib, Unicode) plus [Symphonia](https://github.com/pdeljanov/Symphonia)
under MPL-2.0. See [THIRD-PARTY.md](THIRD-PARTY.md). yt-dlp and ffmpeg are
separate programs that Tetplayer runs; they are not part of it.
