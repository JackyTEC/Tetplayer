# Writing plugins

Plugins are Lua 5.4 scripts. Each one lives in its own folder inside
`plugins/`:

```
plugins/
  my-plugin/
    plugin.toml
    plugin.lua
```

Tetplayer looks for the `plugins` folder next to the program, then in the
current directory, then in the data folder (`%APPDATA%\Tetplayer` or
`~/.local/share/tetplayer`). On macOS it looks in the data folder first
(`~/Library/Application Support/Tetplayer`), then inside the app; put your own
plugins in the data folder there. Plugins can be switched off in Settings; that
takes effect after a restart.

## plugin.toml

```toml
id = "my-plugin"            # unique, used for the data folder
name = "My plugin"          # shown in Settings
version = "1.0.0"
author = "You"
description = "One sentence about what it does."
api = 1                     # plugin API version this was written for
entry = "plugin.lua"        # optional, this is the default
enabled_by_default = false  # optional; leave out to have it on from the start
```

A plugin with `enabled_by_default = false` stays off until it is switched on
in Settings.

If `api` is higher than the version the app supports, the plugin is not
loaded and Settings says why.

## plugin.lua

The file returns a table. Any of these functions in it are called by the app:

| Hook | When | Arguments | Return |
|---|---|---|---|
| `on_load()` | Once, after the plugin is loaded | | |
| `on_track_started(track)` | A song starts playing | track | |
| `on_track_finished(track, seconds, counted)` | A song stops (ended, skipped or the app closed) | track, seconds listened, whether it counted as a play (a play counts once the song starts playing) | |
| `on_paused()` / `on_resumed()` | Playback paused or resumed | | |
| `on_track_imported(track)` | A song was added or re-read during an import | track | |
| `on_library_changed(count)` | An import finished | number of songs in the library | |
| `on_lookup(track)` | During an online lookup, after the built-in sources | track | a table of `field = value` to fill in, or `nil` |

Hooks run on the interface thread, so keep them short. Use `tet.http` for
network calls; it does not block.

Errors in a hook are caught and written to the plugin log (Settings,
*Show plugin log*). They do not stop the app or other plugins.

### The track table

| Key | Type | Notes |
|---|---|---|
| `id` | integer | Library id, use with `tet.play_track` and friends |
| `path` | string | Full path to the file |
| `title`, `artist`, `album`, `album_artist`, `genre` | string | Empty string when unknown |
| `year`, `track_no`, `disc_no` | integer or nil | |
| `duration` | number | Seconds |
| `codec` | string | `"FLAC"`, `"MP3"`, `"Opus"`, ... |
| `lossless` | boolean | |
| `bitrate` | integer or nil | kbps |
| `sample_rate` | integer or nil | Hz |
| `bit_depth` | integer or nil | Lossless files only |
| `play_count` | integer | |
| `liked` | boolean | |
| `source` | string | `"youtube"`, `"soundcloud"`, ... or empty |
| `source_url` | string | Link to the original page, if known |
| `musicbrainz_id` | string | MusicBrainz recording id, if known |

Fields you can return from `on_lookup` or set with `tet.set_field`:
`title`, `artist`, `album`, `album_artist`, `genre`, `year`, `track_no`,
`disc_no`, `comment`, `source_url`, `source_uploader`. `on_lookup` only fills
fields that are still empty.

## The `tet` table

### Playback

| Function | Does |
|---|---|
| `tet.play()` / `tet.pause()` / `tet.toggle()` | |
| `tet.next()` / `tet.previous()` | |
| `tet.seek(seconds)` | Jump to a position in the current song |
| `tet.set_volume(v)` | `v` from 0 to 1 |
| `tet.play_track(id)` | Play one song now |
| `tet.play_next(id)` | Put a song at the front of the queue |
| `tet.queue_track(id)` | Add a song to the end of the queue |

These are carried out right after your hook returns.

### Library

| Function | Returns |
|---|---|
| `tet.current_track()` | The playing track table, or `nil` |
| `tet.tracks()` | An array of every track table (can be large) |
| `tet.set_field(id, field, value)` | Changes one detail of a song and saves it |

### Interface

| Function | Does |
|---|---|
| `tet.register_command(label, fn)` | Adds an entry under *Plugins* in the sidebar. `fn` runs when clicked. Call it from `on_load`. |
| `tet.notify(text)` | Shows a short message in the corner |
| `tet.ask(title, label, fn)` | Shows a box to type into. `fn(text)` runs when OK is pressed; nothing runs on Cancel. `label` can be `nil`. |
| `tet.status(text)` | Shows a line in the sidebar, for work that takes a while. `tet.status(nil)` removes it. |
| `tet.log(text)` | Writes to the plugin log and the console |
| `tet.t(key)` | Interface text for a locale key, or `nil` (see `locales/en.toml`) |

### Storage

| Function | Does |
|---|---|
| `tet.data_dir()` | A folder only your plugin uses; it is created for you |
| `tet.store_get(key)` | Reads a saved string, or `nil` |
| `tet.store_set(key, value)` | Saves a string; pass `nil` to delete |

`store_get` and `store_set` keep a small JSON file in the data folder. For
anything bigger, use Lua's `io` library inside `tet.data_dir()`.

### Timers and the network

```lua
tet.after(5, function()
  tet.log("five seconds later")
end)

tet.http({
  url = "https://example.org/api",
  method = "POST",                 -- default "GET"
  body = '{"hello":"world"}',      -- optional
  headers = { ["Content-Type"] = "application/json" },
}, function(status, body, err)
  if err then
    tet.log("failed: " .. err)
  else
    tet.log("got " .. status)
  end
end)
```

`tet.http` returns immediately and calls your function on the interface
thread when the response arrives. Responses are limited to 4 MB.

### Downloading and adding songs

```lua
local folder = tet.album_folder("Some Album")   -- where this album's songs go
local path = folder .. "/01. First song.flac"

tet.download("https://example.org/first.flac", path, function(ok, err)
  if not ok then
    tet.log("failed: " .. err)
    return
  end
  tet.import({
    { path = path, title = "First song", album = "Some Album", track_no = 1 },
  })
end)
```

| Function | Does |
|---|---|
| `tet.music_dir()` | The download folder from Settings |
| `tet.album_folder(album)` | The folder for an album inside it, or the download folder itself when album folders are off or `album` is empty |
| `tet.download(url, path, fn)` | Saves a file to `path` (a full path; missing folders are made) without blocking. `fn(ok, err)` runs when done. Up to 200 MB. |
| `tet.import(items)` | Adds files to the library. Each item is a path, or a table with `path` and details to fill in. |

Details given to `tet.import` fill fields the file's own tags leave empty, or
that were only guessed from the file name. They use the field names listed
under the track table, plus `cover`: the path of a picture to use when the
song has none. Files that don't exist are skipped.

Requests and downloads go through the proxy from Settings, or `HTTPS_PROXY`
when none is set; hosts listed in `NO_PROXY` are reached directly.

### Other values

- `tet.version`: the app version, for example `"0.1.0"`.
- `tet.api_version`: the plugin API version, currently `2`. Version 2 added
  `ask`, `status`, `download`, `import`, `music_dir`, `album_folder` and
  `enabled_by_default`.

## Trust

Plugins run with the same rights as the app: they can read and write files
and reach the network. Only install plugins you trust, the same as any other
program.

## Examples

- `plugins/listening-log`: hooks, `data_dir`, `register_command`, file output.
- `plugins/listenbrainz`: `tet.http`, building JSON, reading a token file.
- `plugins/khinsider`: `tet.ask`, `tet.status`, reading web pages,
  `tet.download` and `tet.import`; off by default.

## Changing the API

The host side is `src/plugins.rs`. When you add a function, add it here too.
If you change or remove something, raise `API_VERSION` in that file so old
plugins are reported instead of failing in odd ways.
