# How Tetplayer is put together

A single Rust binary, and a library for Android. The interface is [egui](https://github.com/emilk/egui)
drawn with OpenGL; there is no web view.

```
src/
  main.rs           starts the desktop app, --inspect
  lib.rs            the modules, shared by desktop and Android
  desktop.rs        window options, fonts, eframe
  app.rs            App: owns everything, turns commands into actions
  session.rs        queue and position kept between runs (phones)
  paths.rs          where data and resource folders are
  settings.rs       settings.toml
  i18n.rs           loads locales/*.toml, t() / tf() / tn()
  theme.rs          loads themes/*.toml, applies them to egui
  fonts.rs          system UI font, CJK font on demand (memory-mapped)
  covers.rs         cover cache on disk + texture cache in memory
  analysis.rs       the "Check audio" measurements
  ytdlp.rs          finding/installing yt-dlp, video details, downloads
  media.rs          Windows SMTC / Linux MPRIS through souvlaki
  plugins.rs        Lua host and the tet.* API
  library/
    mod.rs          Library: tracks in memory, albums and artists derived
    track.rs        Track struct, editable field names, origin ids
    db.rs           SQLite schema and queries
    import.rs       background import thread
  metadata/
    mod.rs          reading a file: tags, yt-dlp sidecars, file names
    source.rs       URL and file-name parsing (YouTube ids, "Artist - Title")
    quality.rs      quality tiers and audio-check warnings
    online.rs       Provider trait, YouTube / MusicBrainz / Cover Art Archive
    tags.rs         writing details, cover and source link into files
  player/
    mod.rs          audio thread: output device and current sink
    source.rs       file -> f32 samples (symphonia, plus Opus)
    queue.rs        play order, shuffle, repeat, "play next"
  ui/
    mod.rs          View and Cmd enums, shared widgets, top-level layout
    header.rs       transport buttons, now-playing panel, volume
    sidebar.rs      search, navigation, playlists, import
    albums.rs       album grid, album page, artists
    songs.rs        song tables and list pages
    info.rs         song details page
    queue_view.rs   queue
    settings_view.rs
    dialogs.rs      edit details, names, confirmations
    download.rs     the "Download from a link" dialog
    icons.rs        vector icons
  mobile/           the phone interface; same View, Cmd and Core as ui/
    mod.rs          tabs, pages, going back, insets
    widgets.rs      bars, rows, buttons, sheets for touch
    library.rs      albums, artists, songs, playlists, search
    player.rs       mini player, full player, queue
    sheets.rs       menus and choices that slide up
    forms.rs        edit details
    browse.rs       folder browser for importing
    download.rs     download from a link
    settings.rs
  android/          system side for Android, see docs/ANDROID.md
```

`ui/` and `mobile/` draw the same state and push the same commands, so an
action added to `ui::Cmd` needs a button in both.

## The frame loop

`App::update` runs whenever egui repaints:

1. Read the audio thread's status (position, ended, errors).
2. Handle OS media-key events, finished imports, lookups and audio checks,
   and actions queued by plugins.
3. Draw the interface. Views get `&Core` (read-only state) and
   `&mut UiState` (view-only state such as selection and scroll), and push
   `Cmd` values describing what the user asked for.
4. Carry out the commands in `App::apply`.
5. Ask egui to repaint again only if something is moving.

Because drawing code never changes the library or the player directly, a
new view cannot get the app into a strange state, and every user action is
listed in one place (`ui::Cmd`).

## Threads

| Thread | Job |
|---|---|
| main | interface, library, plugins |
| `audio` | owns the output device; takes commands over a channel |
| `import` | walks folders, reads files, stores covers |
| `lookup` | online providers, one request at a time |
| `analysis` | audio checks |
| `covers-0`, `covers-1` | decode cover images to textures |

Worker threads talk to the main thread over channels and call
`request_repaint` when they have something.

## Where song details live

The music file is the main record. Edits, covers, album changes, online
lookup results and downloads are written into the file's own tags
(`metadata/tags.rs`) when *Save changes into the music files* is on, which
is the default. The database keeps a copy for speed, plus things that only
make sense for one listener: play counts, skips, likes, playlists, the audio
check, and which source each detail came from.

`App::write_files` is the one place that writes tags. It holds back writes to
the song that is playing until it stops, so the decoder never reads a file
that is being rewritten.

## Data

- `library.sqlite` holds tracks, playlists and a play log. The schema is in
  `library/db.rs`; bump `SCHEMA_VERSION` and add a step in `migrate` when you
  change it.
- `covers/<hash>.jpg` are covers scaled to at most 640 px. Each distinct
  image is stored once.
- `settings.toml` is plain TOML; unknown keys are ignored and missing ones
  take defaults.
- `plugin-data/<id>/` belongs to each plugin.

## Common changes

**A new page.** Add a variant to `ui::View`, a function that draws it, a
branch in `ui::draw` and in `mobile`, and a sidebar entry if it needs one. Put its text in
`locales/en.toml`.

**A new user action.** Add a `ui::Cmd` variant, push it from the view, and
handle it in `App::apply`.

**A new source of song details.** Implement `metadata::online::Provider`
and add it to `default_providers()`. Providers run in order, may update the
query for later providers, and should only push fields they are sure about.
Add an origin id to `library::track::origin` and a label under `[origin]` in
the locale files. Lua plugins can do the same through `on_lookup` without
touching Rust.

**A new file format.** Container support comes from symphonia; enable the
feature in `Cargo.toml`. If symphonia has no decoder for the codec, add a
`Decoder` variant in `player/source.rs`, like the one for Opus. Add the
extension to `metadata::AUDIO_EXTENSIONS` and a display name in
`codec_display`.

**A new quality warning.** Measure it in `analysis.rs` (add a field to
`library::Analysis`, which is stored as JSON so old rows still load), decide
when it applies in `quality::flags`, and describe it under `[quality.flag]`.

**A new setting.** Add a field with a default to `Settings`, a control in
`settings_view.rs`, and react to the change in `App::apply_settings`.

## Keeping resource use down

- egui only repaints on input or when asked. While a song plays the app asks
  for four frames a second (one when unfocused, one every five seconds when
  minimised) and none otherwise.
- The OpenGL backend is used instead of wgpu, with no multisampling or depth
  buffer.
- Covers are decoded off the main thread at the size they are drawn (three
  sizes) and textures not drawn recently are dropped.
- Song lists are virtualised: only visible rows are laid out.
- Sorting results are cached per library revision.
- System fonts are memory-mapped, and the CJK font is only loaded when the
  library contains CJK text.

## Testing

`cargo test` runs the unit tests. `cargo run --release -- --inspect FILE...`
shows what the metadata and analysis code make of real files.
`TETPLAYER_DATA=/tmp/tet cargo run` uses a throwaway library.
`cargo run --release -- --phone` shows the phone layout in a window.
