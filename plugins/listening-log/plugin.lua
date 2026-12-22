-- Listening log: appends one line per finished song to listening-log.csv in
-- this plugin's data folder. A small, complete example of a plugin.

local M = {}

local function log_path()
  return slop.data_dir() .. "/listening-log.csv"
end

-- Quote a value for CSV.
local function csv(value)
  local s = tostring(value or "")
  return '"' .. s:gsub('"', '""') .. '"'
end

function M.on_load()
  local f = io.open(log_path(), "r")
  if f then
    f:close()
  else
    f = io.open(log_path(), "w")
    if f then
      f:write("time,title,artist,album,seconds_heard,counted\n")
      f:close()
    end
  end

  slop.register_command("Open listening log", function()
    slop.notify("The log is at " .. log_path())
  end)
end

-- Called when a song stops: it ended, or you skipped it.
-- `seconds` is how long you listened; `counted` says whether it counted as a play.
function M.on_track_finished(track, seconds, counted)
  if seconds < 1 then
    return
  end
  local f = io.open(log_path(), "a")
  if not f then
    slop.log("could not open " .. log_path())
    return
  end
  f:write(table.concat({
    csv(os.date("!%Y-%m-%dT%H:%M:%SZ")),
    csv(track.title),
    csv(track.artist),
    csv(track.album),
    string.format("%.0f", seconds),
    tostring(counted),
  }, ",") .. "\n")
  f:close()
end

return M
