#!/bin/bash
# Builds Tetplayer.app and Tetplayer.dmg for this Mac's processor.
#
#   bash packaging/macos/package.sh
#
# Both end up in target/macos. The app is signed "ad hoc", which Apple silicon
# needs to run it at all. To sign it with an Apple Developer ID instead, set
# SIGN_IDENTITY to the certificate's name.
set -euo pipefail
cd "$(dirname "$0")/../.."

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-12.0}"
identity="${SIGN_IDENTITY:--}"
out=target/macos
app="$out/Tetplayer.app"

case "$(uname -m)" in
  arm64) deno=aarch64-apple-darwin ;;
  x86_64) deno=x86_64-apple-darwin ;;
  *) echo "Unknown processor: $(uname -m)" >&2; exit 1 ;;
esac

cargo build --release

rm -rf "$out"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$app/Contents/Resources"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed "s/<string>VERSION</<string>$version</" packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp target/release/tetplayer "$app/Contents/MacOS/"
cp packaging/macos/Tetplayer.icns "$app/Contents/Resources/"
cp -R locales themes plugins README.md LICENSE THIRD-PARTY.md "$app/Contents/Resources/"

# Ship Deno so YouTube downloads work with no setup. Only programs may be in
# Helpers, or signing fails, so its licence goes with the other documents.
curl -fsSL --retry 3 -o "$out/deno.zip" \
  "https://github.com/denoland/deno/releases/latest/download/deno-$deno.zip"
unzip -q "$out/deno.zip" deno -d "$app/Contents/Helpers"
chmod 755 "$app/Contents/Helpers/deno"
rm "$out/deno.zip"
curl -fsSL --retry 3 -o "$app/Contents/Resources/deno-LICENSE.md" \
  https://raw.githubusercontent.com/denoland/deno/main/LICENSE.md

# Deno keeps the signature its authors gave it.
if [ "$identity" = "-" ]; then
  codesign --force --sign - "$app"
else
  codesign --force --options runtime --timestamp --sign "$identity" "$app"
fi
codesign --verify --strict --verbose=2 "$app"

# A disk image with the app next to a shortcut to Applications.
stage="$out/dmg"
mkdir "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
for try in 1 2 3; do
  if hdiutil create -volname Tetplayer -srcfolder "$stage" -ov -format UDZO "$out/Tetplayer.dmg"; then
    break
  fi
  # hdiutil sometimes reports "Resource busy" on a busy machine.
  [ "$try" = 3 ] && exit 1
  sleep 5
done
rm -rf "$stage"
echo "Made $app and $out/Tetplayer.dmg"
