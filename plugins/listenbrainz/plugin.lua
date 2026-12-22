-- ListenBrainz scrobbler.
--
-- Put your user token (from https://listenbrainz.org/settings/) in a file
-- called token.txt inside this plugin's data folder. Use the
-- "ListenBrainz: where is my token file?" command to see where that is.
-- Without a token the plugin does nothing.

local M = {}
local API = "https://api.listenbrainz.org/1/submit-listens"

local function read_token()
  local f = io.open(slop.data_dir() .. "/token.txt", "r")
  if not f then return nil end
  local token = f:read("*l")
  f:close()
  if token then token = token:gsub("%s+", "") end
  if token == "" then return nil end
  return token
end

-- Minimal JSON string escaping.
local function json_string(s)
  s = tostring(s or "")
  s = s:gsub('\\', '\\\\'):gsub('"', '\\"'):gsub('\n', '\\n'):gsub('\r', '\\r'):gsub('\t', '\\t')
  return '"' .. s .. '"'
end

local function payload(kind, track, listened_at)
  local parts = {
    '"artist_name":' .. json_string(track.artist),
    '"track_name":' .. json_string(track.title),
  }
  if track.album and track.album ~= "" then
    table.insert(parts, '"release_name":' .. json_string(track.album))
  end
  local info = '"additional_info":{"media_player":"Slopplayer","submission_client":"Slopplayer","submission_client_version":'
    .. json_string(slop.version)
  if track.duration then
    info = info .. ',"duration_ms":' .. string.format("%d", track.duration * 1000)
  end
  if track.musicbrainz_id and track.musicbrainz_id ~= "" then
    info = info .. ',"recording_mbid":' .. json_string(track.musicbrainz_id)
  end
  if track.source_url and track.source_url ~= "" then
    info = info .. ',"origin_url":' .. json_string(track.source_url)
  end
  info = info .. "}"
  table.insert(parts, info)
  local listen = '{"track_metadata":{' .. table.concat(parts, ",") .. '}'
  if listened_at then
    listen = listen .. ',"listened_at":' .. string.format("%d", listened_at)
  end
  listen = listen .. "}"
  return '{"listen_type":"' .. kind .. '","payload":[' .. listen .. ']}'
end

local function submit(kind, track, listened_at)
  local token = read_token()
  if not token or track.artist == "" then return end
  slop.http({
    url = API,
    method = "POST",
    body = payload(kind, track, listened_at),
    headers = { ["Authorization"] = "Token " .. token, ["Content-Type"] = "application/json" },
  }, function(status, body, err)
    if err then
      slop.log("request failed: " .. err)
    elseif status ~= 200 then
      slop.log("ListenBrainz answered " .. status .. ": " .. tostring(body))
    end
  end)
end

local started_at = nil

function M.on_load()
  slop.register_command("ListenBrainz: where is my token file?", function()
    slop.notify("Put your token in " .. slop.data_dir() .. "/token.txt")
  end)
  if not read_token() then
    slop.log("no token.txt yet, so nothing will be sent")
  end
end

function M.on_track_started(track)
  started_at = os.time()
  submit("playing_now", track, nil)
end

-- Only plays that counted (by the "count a play after" setting) are sent.
function M.on_track_finished(track, seconds, counted)
  if counted then
    submit("single", track, started_at or os.time())
  end
end

return M
