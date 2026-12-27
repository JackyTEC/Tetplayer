-- KHInsider albums: downloads every song of an album page on
-- downloads.khinsider.com into the music folder and adds them to the library.
--
-- An album page lists its songs; each song has its own page with the links to
-- the files. Songs are fetched one at a time, FLAC when offered, else MP3.

local M = {}

local SITE = "https://downloads.khinsider.com"
local PREFER = { "flac", "mp3", "m4a", "ogg" }
local SEP = package.config:sub(1, 1)

-- Interface text comes from locales/*.toml ([plugin.khinsider]).
local function T(key, vars)
  local s = tet.t("plugin.khinsider." .. key) or key
  for k, v in pairs(vars or {}) do
    s = s:gsub("{" .. k .. "}", (tostring(v):gsub("%%", "%%%%")))
  end
  return s
end

local ENTITIES = { amp = "&", lt = "<", gt = ">", quot = '"', apos = "'", nbsp = " " }

local function unescape(s)
  s = s:gsub("&#[xX](%x+);", function(h) return utf8.char(tonumber(h, 16)) end)
  s = s:gsub("&#(%d+);", function(d) return utf8.char(tonumber(d)) end)
  s = s:gsub("&(%a+);", function(n) return ENTITIES[n] or ("&" .. n .. ";") end)
  return s
end

local function text_of(html)
  local s = html:gsub("<[^>]*>", ""):gsub("%s+", " ")
  return unescape(s):match("^%s*(.-)%s*$")
end

local function url_decode(s)
  return (s:gsub("%%(%x%x)", function(h) return string.char(tonumber(h, 16)) end))
end

local function absolute(href)
  if href:match("^https?://") then
    return href
  elseif href:sub(1, 2) == "//" then
    return "https:" .. href
  end
  return SITE .. href
end

-- A name Windows and Linux both accept.
local function safe_name(s)
  s = s:gsub('[<>:"/\\|%?%*%c]', "_"):gsub("[%. ]+$", "")
  if s == "" then
    s = "track"
  end
  return s
end

local function exists(path)
  local f = io.open(path, "rb")
  if f then
    f:close()
    return true
  end
  return false
end

--- Page parsing ---------------------------------------------------------------

-- Returns the album details and its songs, or nil and a reason.
local function parse_album(html, page_url)
  local album = {}
  local content = html:match('id="pageContent"(.*)') or html
  album.title = content:match("<h2>(.-)</h2>")
  if album.title then
    album.title = text_of(album.title)
  else
    local title = html:match("<title>(.-)</title>") or ""
    album.title = text_of(title):gsub("%s*%(%d%d%d%d%).*$", ""):gsub("%s*MP3 %- Download.*$", "")
  end
  album.year = content:match("Year:%s*<b>(%d%d%d%d)</b>")
  local composer = content:match("Composed by:%s*(.-)<br")
  if composer then
    album.composer = text_of(composer)
  end
  local cover = content:match('class="albumImage".-<a href="([^"]+)"')
  if cover then
    album.cover = absolute(cover)
  end

  local list = html:match('<table id="songlist">(.-)</table>')
  if not list then
    return nil, T("no_songs")
  end
  local slug = page_url:match("/album/([^/?#]+)")
  local songs, seen = {}, {}
  for row in list:gmatch("<tr[^>]*>(.-)</tr>") do
    local href = row:match('href="([^"]*/album/' .. slug:gsub("%p", "%%%0") .. '/[^"]+)"')
    if href and not seen[href] then
      seen[href] = true
      local song = { page = absolute(href) }
      -- Cells before the name hold the disc and track numbers; the name is
      -- the first link text in the clickable cells that is not a length or
      -- a size. The cell before them only holds a download icon.
      local numbers = {}
      for attrs, cell in row:gmatch("<td([^>]*)>(.-)</td>") do
        if attrs:find("clickable%-row") then
          local t = text_of(cell)
          if not song.title and t ~= "" and not t:match("^%d+:%d%d$")
            and not t:match("^[%d%.,]+%s*[KMG]B$") then
            song.title = t
          end
        elseif not song.title and not cell:find("<a ") then
          local n = text_of(cell):match("^(%d+)%.?$")
          if n then
            numbers[#numbers + 1] = tonumber(n)
          end
        end
      end
      if #numbers >= 2 then
        song.disc, song.track = numbers[#numbers - 1], numbers[#numbers]
      elseif #numbers == 1 then
        song.track = numbers[1]
      end
      songs[#songs + 1] = song
    end
  end
  if #songs == 0 then
    return nil, T("no_songs")
  end
  return album, songs
end

-- The best file link on a song's page.
local function pick_file(html)
  local found = {}
  for href in html:gmatch('href="([^"]+)"') do
    local ext = href:match("%.(%w+)$")
    if ext and href:match("^https?://") and not href:find("khinsider%.com") then
      ext = ext:lower()
      found[ext] = found[ext] or href
    end
  end
  for _, ext in ipairs(PREFER) do
    if found[ext] then
      return found[ext], ext
    end
  end
end

--- Downloading ----------------------------------------------------------------

local job -- the album being downloaded, or nil

local function finish(message)
  local j = job
  job = nil
  tet.status(nil)
  if j and #j.imports > 0 then
    tet.import(j.imports)
  end
  tet.notify(message)
end

local function fail(message, url)
  tet.log(message .. (url and (" (" .. url .. ")") or ""))
  finish(message)
end

local next_song

local function fetch(url, on_ok)
  tet.http({ url = url }, function(status, body, err)
    if not job then
      return
    end
    if status ~= 200 then
      fail(T("failed", { error = err or ("HTTP " .. status) }), url)
      return
    end
    on_ok(body)
  end)
end

local function fields_for(song, j)
  return {
    title = song.title,
    album = j.album.title,
    album_artist = j.album.composer,
    artist = j.album.composer,
    year = j.album.year,
    track_no = song.track,
    disc_no = song.disc,
    source_url = song.page,
    cover = j.cover_path,
  }
end

local function add(song, path)
  local item = fields_for(song, job)
  item.path = path
  job.imports[#job.imports + 1] = item
end

next_song = function()
  if not job then
    return
  end
  if job.stop then
    finish(T("stopped", { done = job.index - 1, total = #job.songs }))
    return
  end
  job.index = job.index + 1
  local song = job.songs[job.index]
  if not song then
    finish(T("done", { count = #job.imports, album = job.album.title }))
    return
  end
  tet.status(T("progress", { done = job.index, total = #job.songs, title = song.title or "" }))
  fetch(song.page, function(html)
    local url, ext = pick_file(html)
    if not url then
      tet.log(T("no_file", { url = song.page }))
      tet.after(0.3, next_song)
      return
    end
    local name = safe_name(url_decode(url:match("([^/]+)$"):gsub("%.%w+$", "")))
    local path = job.folder .. SEP .. name .. "." .. ext
    if exists(path) then
      add(song, path)
      tet.after(0.1, next_song)
      return
    end
    tet.download(url, path, function(ok, err)
      if not job then
        return
      end
      if ok then
        add(song, path)
      else
        tet.log(T("failed", { error = err or "" }) .. " (" .. url .. ")")
        job.failed = job.failed + 1
      end
      -- A short pause between songs, to go easy on the site.
      tet.after(0.5, next_song)
    end)
  end)
end

local function start(link)
  link = link:match("^%s*(.-)%s*$"):gsub("[?#].*$", ""):gsub("/+$", "")
  if not link:match("^https?://") then
    link = "https://" .. link
  end
  if not link:match("^https?://downloads%.khinsider%.com/game%-soundtracks/album/[^/]+$") then
    tet.notify(T("bad_link"))
    return
  end
  job = { stop = false, index = 0, imports = {}, failed = 0 }
  tet.status(T("reading"))
  fetch(link, function(html)
    local album, songs = parse_album(html, link)
    if not album then
      fail(songs)
      return
    end
    job.album, job.songs = album, songs
    job.folder = tet.album_folder(album.title)
    tet.notify(T("starting", { count = #songs, album = album.title }))
    if not album.cover then
      next_song()
      return
    end
    -- The cover goes in the album folder and into each song's details.
    local ext = (album.cover:match("%.(%w+)$") or "jpg"):lower()
    local path = job.folder .. SEP .. "cover." .. ext
    tet.download(album.cover, path, function(ok)
      if job and ok then
        job.cover_path = path
      end
      next_song()
    end)
  end)
end

function M.on_load()
  tet.register_command(T("command"), function()
    if job then
      job.stop = true
      tet.notify(T("stopping"))
      return
    end
    tet.ask(T("ask_title"), T("ask_label"), start)
  end)
end

return M
