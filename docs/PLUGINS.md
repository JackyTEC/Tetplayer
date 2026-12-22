# Writing plugins

Plugins are Lua 5.4 scripts. Each one lives in its own folder inside
`plugins/`:

```
plugins/
  my-plugin/
    plugin.toml
    plugin.lua
```

Slopplayer looks for the `plugins` folder next to the program, then in the
current directory, then in the data folder (`%APPDATA%\Slopplayer` or
`~/.local/share/slopplayer`). Plugins can be switched off in Settings; that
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
```

If `api` is higher than the version the app supports, the plugin is not
loaded and Settings says why.

## plugin.lua

The file returns a table. Any of these functions in it are called by the app:

| Hook | When | Arguments | Return |
|---|---|---|---|
| `on_load()` | Once, after the plugin is loaded | | |
| `on_track_started(track)` | A song starts playing | track | |
| `on_track_finished(track, seconds, counted)` | A song stops (ended, skipped or the app closed) | track, seconds listened, whether it counted as a play | |
| `on_paused()` / `on_resumed()` | Playback paused or resumed | | |
| `on_track_imported(track)` | A song was added or re-read during an import | track | |
| `on_library_changed(count)` | An import finished | number of songs in the library | |
| `on_lookup(track)` | During an online lookup, after the built-in sources | track | a table of `field = value` to fill in, or `nil` |

Hooks run on the interface thread, so keep them short. Use `slop.http` for
network calls; it does not block.

Errors in a hook are caught and written to the plugin log (Settings,
*Show plugin log*). They do not stop the app or other plugins.

### The track table

| Key | Type | Notes |
|---|---|---|
| `id` | integer | Library id, use with `slop.play_track` and friends |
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

Fields you can return from `on_lookup` or set with `slop.set_field`:
`title`, `artist`, `album`, `album_artist`, `genre`, `year`, `track_no`,
`disc_no`, `comment`, `source_url`, `source_uploader`. `on_lookup` only fills
fields that are still empty.

## The `slop` table

### Playback

| Function | Does |
|---|---|
| `slop.play()` / `slop.pause()` / `slop.toggle()` | |
| `slop.next()` / `slop.previous()` | |
| `slop.seek(seconds)` | Jump to a position in the current song |
| `slop.set_volume(v)` | `v` from 0 to 1 |
| `slop.play_track(id)` | Play one song now |
| `slop.play_next(id)` | Put a song at the front of the queue |
| `slop.queue_track(id)` | Add a song to the end of the queue |

These are carried out right after your hook returns.

### Library

| Function | Returns |
|---|---|
| `slop.current_track()` | The playing track table, or `nil` |
| `slop.tracks()` | An array of every track table (can be large) |
| `slop.set_field(id, field, value)` | Changes one detail of a song and saves it |

### Interface

| Function | Does |
|---|---|
| `slop.register_command(label, fn)` | Adds an entry under *Plugins* in the sidebar. `fn` runs when clicked. Call it from `on_load`. |
| `slop.notify(text)` | Shows a short message in the corner |
| `slop.log(text)` | Writes to the plugin log and the console |
| `slop.t(key)` | Interface text for a locale key, or `nil` (see `locales/en.toml`) |

### Storage

| Function | Does |
|---|---|
| `slop.data_dir()` | A folder only your plugin uses; it is created for you |
| `slop.store_get(key)` | Reads a saved string, or `nil` |
| `slop.store_set(key, value)` | Saves a string; pass `nil` to delete |

`store_get` and `store_set` keep a small JSON file in the data folder. For
anything bigger, use Lua's `io` library inside `slop.data_dir()`.

### Timers and the network

```lua
slop.after(5, function()
  slop.log("five seconds later")
end)

slop.http({
  url = "https://example.org/api",
  method = "POST",                 -- default "GET"
  body = '{"hello":"world"}',      -- optional
  headers = { ["Content-Type"] = "application/json" },
}, function(status, body, err)
  if err then
    slop.log("failed: " .. err)
  else
    slop.log("got " .. status)
  end
end)
```

`slop.http` returns immediately and calls your function on the interface
thread when the response arrives. Responses are limited to 4 MB.

### Other values

- `slop.version`: the app version, for example `"0.1.0"`.
- `slop.api_version`: the plugin API version, currently `1`.

## Trust

Plugins run with the same rights as the app: they can read and write files
and reach the network. Only install plugins you trust, the same as any other
program.

## Examples

- `plugins/listening-log`: hooks, `data_dir`, `register_command`, file output.
- `plugins/listenbrainz`: `slop.http`, building JSON, reading a token file.

## Changing the API

The host side is `src/plugins.rs`. When you add a function, add it here too.
If you change or remove something, raise `API_VERSION` in that file so old
plugins are reported instead of failing in odd ways.
