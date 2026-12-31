#!/usr/bin/env bash
# Builds the programs the Android app brings along for downloads: Python (made
# by the Chaquopy project), ffmpeg with ffprobe, and QuickJS. They end up in
# android/app/tools/, where Gradle packs them from.
#
#   ANDROID_NDK_HOME=... android/build-tools.sh arm64-v8a x86_64
#
# `host` instead builds ffmpeg and QuickJS for this Linux computer, to try the
# same options without a phone. Everything downloaded is checked against the
# sums below. Finished parts are not built again; delete android/app/tools and
# android/.tools to start over.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
out=$here/app/tools
work=$here/.tools
api=26
jobs=$(nproc)

quickjs=0.12.1
ffmpeg=7.1.1
opus=1.5.2
lame=3.100
python=3.14.8-0
github=https://codeload.github.com
chaquopy=com/chaquo/python/target/$python/target-$python
central=https://repo1.maven.org/maven2
# Google's copy of it, because the original turns busy build servers away.
mirror=https://maven-central.storage-download.googleapis.com/maven2

mkdir -p "$work/get" "$out"

# get FILE SHA256 URL...
get() {
    local file=$work/get/$1 sum=$2 url
    shift 2
    if [ ! -f "$file" ]; then
        for url in "$@"; do
            curl -fsSL --retry 6 --retry-all-errors --retry-delay 5 -o "$file.part" "$url" && break
        done
        mv "$file.part" "$file"
    fi
    echo "$sum  $file" | sha256sum --check --quiet
}

# unpack FILE FOLDER
unpack() {
    rm -rf "$2"
    mkdir -p "$2"
    tar -xf "$work/get/$1" -C "$2" --strip-components=1
}

sources() {
    get quickjs.tar.gz c2c54b76ca2f52ffea49658a61c5111449cfe0f94e62510bd3bd7a12e2e18884 \
        "$github/quickjs-ng/quickjs/tar.gz/refs/tags/v$quickjs"
    get ffmpeg.tar.gz f117507dc501f2a6c11f9241d8d0c3213846cfad91764361af37befd6b6c523d \
        "$github/FFmpeg/FFmpeg/tar.gz/refs/tags/n$ffmpeg"
    get opus.tar.gz 9480e329e989f70d69886ded470c7f8cfe6c0667cc4196d4837ac9e668fb7404 \
        "$github/xiph/opus/tar.gz/refs/tags/v$opus"
    get lame.tar.gz ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e \
        "https://downloads.sourceforge.net/project/lame/lame/$lame/lame-$lame.tar.gz" \
        "https://archive.ubuntu.com/ubuntu/pool/main/l/lame/lame_$lame.orig.tar.gz"
}

# Sets the compiler for one kind of processor.
toolchain() {
    abi=$1
    b=$work/$abi
    prefix=$b/prefix
    programs=$out/jniLibs/$abi
    [ "$abi" = host ] && programs=$b/bin
    mkdir -p "$b" "$programs"
    cmake_flags=(-G Ninja -DCMAKE_BUILD_TYPE=Release)
    ldflags=
    case $abi in
        arm64-v8a) triple=aarch64-linux-android arch=aarch64 ;;
        x86_64) triple=x86_64-linux-android arch=x86_64 ;;
        host)
            CC=cc CXX=c++ AR=ar NM=nm RANLIB=ranlib STRIP=strip arch=$(uname -m)
            return
            ;;
        *) echo "unknown processor: $abi" >&2 && exit 1 ;;
    esac
    : "${ANDROID_NDK_HOME:?set it to where the Android NDK is}"
    local bin=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
    CC=$bin/$triple$api-clang CXX=$bin/$triple$api-clang++
    AR=$bin/llvm-ar NM=$bin/llvm-nm RANLIB=$bin/llvm-ranlib STRIP=$bin/llvm-strip
    # Newer phones have memory pages of 16 KB.
    ldflags=-Wl,-z,max-page-size=16384
    cmake_flags+=(
        "-DCMAKE_TOOLCHAIN_FILE=$ANDROID_NDK_HOME/build/cmake/android.toolchain.cmake"
        "-DANDROID_ABI=$abi" "-DANDROID_PLATFORM=android-$api"
        "-DCMAKE_EXE_LINKER_FLAGS=$ldflags"
    )
}

# Programs are called lib*.so because Android unpacks nothing else.
install_program() {
    cp "$1" "$programs/lib$2.so"
    "$STRIP" "$programs/lib$2.so"
}

build_quickjs() {
    [ -f "$programs/libqjs.so" ] && return
    unpack quickjs.tar.gz "$b/quickjs"
    cmake -S "$b/quickjs" -B "$b/quickjs/out" "${cmake_flags[@]}"
    cmake --build "$b/quickjs/out" --target qjs_exe
    install_program "$b/quickjs/out/qjs" qjs
}

build_opus() {
    [ -f "$prefix/lib/libopus.a" ] && return
    unpack opus.tar.gz "$b/opus"
    # There is no git folder to take the version from.
    echo "PACKAGE_VERSION=\"$opus\"" >"$b/opus/package_version"
    cmake -S "$b/opus" -B "$b/opus/out" "${cmake_flags[@]}" \
        "-DCMAKE_INSTALL_PREFIX=$prefix" -DCMAKE_INSTALL_LIBDIR=lib \
        -DBUILD_SHARED_LIBS=OFF -DOPUS_BUILD_PROGRAMS=OFF -DBUILD_TESTING=OFF
    cmake --build "$b/opus/out" --target install
}

build_lame() {
    [ -f "$prefix/lib/libmp3lame.a" ] && return
    unpack lame.tar.gz "$b/lame"
    (
        cd "$b/lame"
        # Its configure script is older than Android; to it this is Linux.
        CC=$CC AR=$AR RANLIB=$RANLIB NM=$NM \
            CFLAGS="-O2 -fPIC -Wno-implicit-function-declaration" \
            ./configure --host="$arch-linux-gnu" --prefix="$prefix" \
            --disable-shared --enable-static --disable-frontend --disable-decoder
        make -j"$jobs"
        make install
    )
}

# Only what turning any site's sound into Opus, M4A or MP3 can need. Without
# --enable-gpl this is under the LGPL.
build_ffmpeg() {
    [ -f "$programs/libffprobe.so" ] && return
    build_opus
    build_lame
    unpack ffmpeg.tar.gz "$b/ffmpeg"
    echo "$ffmpeg" >"$b/ffmpeg/VERSION" # Else it takes Tetplayer's from git.
    local cross=()
    if [ "$abi" != host ]; then
        cross=(--enable-cross-compile --target-os=android --arch="$arch"
            --cc="$CC" --cxx="$CXX" --ar="$AR" --nm="$NM" --ranlib="$RANLIB" --strip="$STRIP")
    fi
    # The assembly for Intel processors is not position independent.
    [ "$abi" = x86_64 ] && cross+=(--disable-x86asm --disable-inline-asm)
    (
        cd "$b/ffmpeg"
        PKG_CONFIG_LIBDIR=$prefix/lib/pkgconfig ./configure "${cross[@]}" \
            --pkg-config=pkg-config --pkg-config-flags=--static \
            --extra-cflags="-I$prefix/include" --extra-ldflags="-L$prefix/lib $ldflags" \
            --enable-pic --enable-small --disable-debug --disable-doc \
            --disable-autodetect --enable-zlib --disable-network --disable-avdevice \
            --disable-ffplay --disable-hwaccels \
            --disable-encoders --disable-decoders --disable-filters \
            --enable-libopus --enable-libmp3lame \
            --enable-encoder=aac,alac,flac,libmp3lame,libopus,pcm_s16le,pcm_s24le,mjpeg,png \
            --enable-decoder=aac,aac_latm,ac3,eac3,alac,flac,mp1,mp2,mp3,mp3float,opus,vorbis,wmav1,wmav2,wmapro,wmalossless,ape,wavpack,tta,dca,truehd,amrnb,amrwb,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_f32le,pcm_u8,pcm_mulaw,pcm_alaw,adpcm_ms,adpcm_ima_wav,mjpeg,png,webp \
            --enable-filter=aformat,anull,aresample,atrim,volume,format,null,scale,crop,trim
        make -j"$jobs" ffmpeg ffprobe
    )
    install_program "$b/ffmpeg/ffmpeg" ffmpeg
    install_program "$b/ffmpeg/ffprobe" ffprobe
}

# Python's own library, the same for every processor.
build_stdlib() {
    local assets=$out/assets
    [ -d "$assets/python" ] && return
    get python-stdlib.zip "$python_stdlib_sum" \
        "$mirror/$chaquopy-stdlib-pyc.zip" "$central/$chaquopy-stdlib-pyc.zip"
    rm -rf "$work/stdlib"
    mkdir -p "$work/stdlib"
    unzip -q "$work/get/python-stdlib.zip" -d "$work/stdlib"
    # Never needed to run yt-dlp.
    (cd "$work/stdlib" && rm -rf idlelib tkinter turtledemo test ensurepip lib2to3 \
        pydoc_data _pyrepl turtle.pyc venv)
    mkdir -p "$assets/python/lib"
    mv "$work/stdlib" "$assets/python/lib/python3.14"
}

build_python() {
    [ "$abi" = host ] && return
    local native=$out/assets/python-$abi/lib/python3.14/lib-dynload sum
    [ -f "$programs/libpython3.so" ] && return
    case $abi in
        arm64-v8a) sum=$python_arm64_sum ;;
        x86_64) sum=$python_x86_64_sum ;;
    esac
    get "python-$abi.zip" "$sum" \
        "$mirror/$chaquopy-$abi.zip" "$central/$chaquopy-$abi.zip"
    rm -rf "$b/python"
    mkdir -p "$b/python" "$native"
    unzip -q "$work/get/python-$abi.zip" -d "$b/python"
    cp "$b/python/lib-dynload/$abi"/*.so "$native"
    rm -f "$native"/*test*.so "$native"/xx*.so
    cp "$b/python/jniLibs/$abi"/*.so "$programs"
    "$CC" -O2 -fPIE -pie $ldflags -o "$b/python3" "$here/tools/python3.c" \
        -L"$b/python/jniLibs/$abi" -lpython3.14
    install_program "$b/python3" python3
}

python_stdlib_sum=5d31a87468ad6d7db6783e34b7857dcebb7405cf4b33dfeac077e2f9ad20e9f3
python_arm64_sum=13e1b17b2bd52983e13bf830a47317109f51a00ed23ecd91e8bc7d007c3f9033
python_x86_64_sum=1708385fd325d69efd95b97c2c0006840d2f6a756426e6c20b0dd6fa1bdcfe0f

[ $# -gt 0 ] || set -- arm64-v8a x86_64
sources
[ "$*" = host ] || build_stdlib
for a in "$@"; do
    toolchain "$a"
    # One after the other, but each on every core.
    build_quickjs
    build_ffmpeg
    build_python
    ls -l "$programs"
done
