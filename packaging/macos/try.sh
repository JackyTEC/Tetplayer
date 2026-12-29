#!/bin/bash
# Checks a finished Tetplayer.app: opens a song with it, as Finder's "Open
# With" does, and looks for that song in the library.
#
#   bash packaging/macos/try.sh target/macos/Tetplayer.app
set -euo pipefail
app="$1"
dir=$(mktemp -d)
data="$dir/data"

pid=""
finish() {
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
  rm -rf "$dir"
}
trap finish EXIT

mkdir "$dir/music"
song="$dir/music/Try This - A Song.wav"
python3 - "$song" <<'PY'
import math, struct, sys, wave
with wave.open(sys.argv[1], "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(44100)
    w.writeframes(b"".join(struct.pack("<h", int(8000 * math.sin(i / 16))) for i in range(88200)))
PY

"$app/Contents/MacOS/tetplayer" --inspect "$song"

imported() {
  [ -f "$data/library.sqlite" ] &&
    [ "$(sqlite3 "$data/library.sqlite" 'select count(*) from tracks' 2>/dev/null)" = 1 ]
}

open -n --env TETPLAYER_DATA="$data" --stderr "$dir/log.txt" -a "$PWD/${app#"$PWD"/}" "$song"
for _ in $(seq 30); do
  sleep 1
  pid=$(pgrep -n -f "$app/Contents/MacOS/tetplayer" || true)
  if imported; then
    echo "The app opened and imported the song."
    exit 0
  fi
done
echo "::warning::Tetplayer.app did not import a song opened from Finder within 30 seconds"
cat "$dir/log.txt" 2>/dev/null || true
exit 1
