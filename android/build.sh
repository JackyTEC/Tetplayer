#!/usr/bin/env bash
# Builds the Android app: the bundled programs (once), the Rust library, and
# the package.
#
#   ANDROID_HOME=... ANDROID_NDK_HOME=... android/build.sh [arm64-v8a] [x86_64]
#
# Leaves android/app/build/outputs/apk/release/app-release.apk. arm64-v8a is
# for phones, x86_64 for emulators on a computer; both by default.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ANDROID_HOME:?set it to where the Android SDK is}"
: "${ANDROID_NDK_HOME:?set it to where the Android NDK is}"
[ $# -gt 0 ] || set -- arm64-v8a x86_64

android/build-tools.sh "$@"

bin=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
for abi in "$@"; do
    case $abi in
        arm64-v8a) target=aarch64-linux-android ;;
        x86_64) target=x86_64-linux-android ;;
        *) echo "unknown processor: $abi" >&2 && exit 1 ;;
    esac
    under=${target//-/_}
    linker=CARGO_TARGET_$(echo "$under" | tr a-z A-Z)_LINKER
    rustup target add "$target"
    # The page size is for phones with 16 KB memory pages.
    env "$linker=$bin/${target}26-clang" "CC_$under=$bin/${target}26-clang" \
        "CXX_$under=$bin/${target}26-clang++" "AR_$under=$bin/llvm-ar" \
        cargo rustc --release --lib --crate-type cdylib --target "$target" -- \
        -C link-arg=-Wl,-z,max-page-size=16384
    mkdir -p "android/app/rust/$abi"
    cp "target/$target/release/libtetplayer_app.so" "android/app/rust/$abi/"
done

cd android
./gradlew --no-daemon lintRelease assembleRelease
ls -l app/build/outputs/apk/release/
