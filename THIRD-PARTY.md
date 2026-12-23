# Third-party software

Tetplayer's own code is MIT licensed (see `LICENSE`). Release builds also
contain code from these projects, each under its own licence:

| Project | Used for | Licence |
|---|---|---|
| [egui / eframe](https://github.com/emilk/egui) | Interface | MIT OR Apache-2.0 |
| egui default fonts (Ubuntu, Hack, Noto Emoji, emoji-icon-font) | Fallback fonts | Ubuntu Font Licence, OFL-1.1, MIT |
| [Symphonia](https://github.com/pdeljanov/Symphonia) | Audio decoding | MPL-2.0 |
| [opus-decoder](https://crates.io/crates/opus-decoder) | Opus decoding | MIT OR Apache-2.0 |
| [rodio](https://github.com/RustAudio/rodio) and [cpal](https://github.com/RustAudio/cpal) | Audio output | MIT OR Apache-2.0, Apache-2.0 |
| [Lofty](https://github.com/Serial-ATA/lofty-rs) | Reading and writing tags | MIT OR Apache-2.0 |
| [souvlaki](https://github.com/Sinono3/souvlaki) | Media keys, SMTC, MPRIS | MIT |
| [rusqlite](https://github.com/rusqlite/rusqlite) with [SQLite](https://sqlite.org) | Library database | MIT, public domain |
| [mlua](https://github.com/mlua-rs/mlua) with [Lua 5.4](https://www.lua.org) | Plugins | MIT |
| [ureq](https://github.com/algesten/ureq), [rustls](https://github.com/rustls/rustls) | Web requests | MIT OR Apache-2.0, Apache-2.0 OR ISC OR MIT |
| [image](https://github.com/image-rs/image) | Cover art | MIT OR Apache-2.0 |
| [RustFFT](https://github.com/ejmahler/RustFFT) | Audio check | MIT OR Apache-2.0 |
| [rfd](https://github.com/PolyMeilex/rfd) | File dialogs | MIT |

plus about 500 smaller crates, all under permissive licences (MIT,
Apache-2.0, BSD, ISC, Zlib, BSL-1.0, Unicode-3.0, CC0, CDLA-Permissive-2.0).
None are GPL.

**Symphonia (MPL-2.0)** is used unmodified. Its source is available at the
link above. If you change Symphonia's own files, those changes must be
released under MPL-2.0; the rest of Tetplayer is unaffected.

**Not included:** [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense),
[ffmpeg](https://ffmpeg.org) (LGPL/GPL) and [Deno](https://deno.com) (MIT)
are separate programs. Tetplayer runs them if they are installed, or
downloads them when you ask it to. They are never built into Tetplayer.

## Full licence texts for a release

Most of these licences ask that their text ship with binaries. To produce one
file with every dependency's licence, use
[cargo-about](https://github.com/EmbarkStudios/cargo-about):

```sh
cargo install cargo-about
cargo about generate packaging/about.hbs > THIRD-PARTY-LICENSES.html
```

and include `THIRD-PARTY-LICENSES.html` in release packages.
