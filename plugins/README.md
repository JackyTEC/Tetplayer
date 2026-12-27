# Plugins

Each folder here is one plugin: a `plugin.toml` describing it and a Lua file
with its code. They load when Tetplayer starts and can be switched on or off
in Settings.

- `listening-log/`: writes the songs you finish to a CSV file.
- `listenbrainz/`: sends your listens to ListenBrainz. Put your token from
  https://listenbrainz.org/settings/ in `token.txt` in the plugin's data
  folder (use the plugin's sidebar command to see where that is).
- `khinsider/`: downloads a whole album from downloads.khinsider.com into
  your music folder, in FLAC when the site has it. Off by default; switch it
  on in Settings, restart, then use *Download a KHInsider album* in the
  sidebar and paste the album page's link. Run it again to stop.

How to write your own: [docs/PLUGINS.md](../docs/PLUGINS.md).
