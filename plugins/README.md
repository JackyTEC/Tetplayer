# Plugins

Each folder here is one plugin: a `plugin.toml` describing it and a Lua file
with its code. They load when Slopplayer starts and can be switched off in
Settings.

- `listening-log/`: writes the songs you finish to a CSV file.
- `listenbrainz/`: sends your listens to ListenBrainz. Put your token from
  https://listenbrainz.org/settings/ in `token.txt` in the plugin's data
  folder (use the plugin's sidebar command to see where that is).

How to write your own: [docs/PLUGINS.md](../docs/PLUGINS.md).
