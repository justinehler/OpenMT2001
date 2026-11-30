#!/usr/bin/env bash
# Static FFmpeg libraries; only OS C/runtime libraries stay dynamic.
set -euo pipefail
if [[ $# != 2 ]]; then
  echo 'Usage: bash packaging/build-ffmpeg.sh TARGET OUTPUT_DIR' >&2
  exit 2
fi
target=$1
mkdir -p "$2"
output=$(cd "$2" && pwd)
version=8.0.3
source_url="https://ffmpeg.org/releases/ffmpeg-$version.tar.xz"
source_sha256=6136812ea6d4e68bdba27e33c2a94382711cdf4f8602ffef056ff792bd6f9818
case "$target" in
  macos-arm64) platform=(--arch=aarch64 --target-os=darwin); binary=ffmpeg ;;
  windows-x86_64) platform=(--arch=x86_64 --target-os=mingw32 --enable-x86asm --extra-ldflags=-static); binary=ffmpeg.exe ;;
  linux-x86_64) platform=(--arch=x86_64 --target-os=linux --enable-x86asm); binary=ffmpeg ;;
  *) echo "Unsupported FFmpeg target: $target" >&2; exit 2 ;;
esac
# This allowlist is also included verbatim in every package.
configure=(
  --disable-everything --disable-autodetect --disable-iconv --disable-gpl --disable-nonfree
  --disable-version3 --disable-shared --enable-static --disable-network
  --disable-doc --disable-debug --disable-programs --enable-ffmpeg
  --disable-avdevice
  --enable-avcodec --enable-avformat --enable-avfilter --enable-swscale --enable-swresample
  --enable-demuxer=mpegps,mpegvideo,asf --enable-decoder=mpeg1video,mp2,wmav2
  --enable-parser=mpegvideo,mpegaudio
  --enable-muxer=rawvideo,pcm_f32le --enable-encoder=rawvideo,pcm_f32le
  --enable-protocol=file,pipe
  --enable-filter=scale,fps,format,aresample,aformat,anull,null
  "${platform[@]}"
)
mkdir -p "${TMPDIR:-/var/tmp}"
scratch=$(mktemp -d "${TMPDIR:-/var/tmp}/openmt-ffmpeg.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
archive="$scratch/ffmpeg-$version.tar.xz"
curl --fail --location --retry 2 "$source_url" --output "$archive"
python3 - "$archive" "$source_sha256" <<'PY'
import hashlib, pathlib, sys
actual = hashlib.sha256(pathlib.Path(sys.argv[1]).read_bytes()).hexdigest()
if actual != sys.argv[2]:
    raise SystemExit(f"FFmpeg source checksum mismatch: {actual}")
PY
tar -xf "$archive" -C "$scratch"
cd "$scratch/ffmpeg-$version"
./configure "${configure[@]}"
make -j"${FFMPEG_BUILD_JOBS:-2}" "$binary"
./"$binary" -hide_banner -buildconf > "$scratch/buildconf.txt" 2>&1
./"$binary" -hide_banner -L > "$scratch/license.txt" 2>&1
if ! grep -q 'GNU Lesser General Public' "$scratch/license.txt" ||
   ! grep -q 'version 2.1' "$scratch/license.txt" ||
   grep -Eq -- '--enable-(gpl|nonfree)|GNU General Public' "$scratch/license.txt" "$scratch/buildconf.txt"; then
  echo 'FFmpeg is not the expected LGPL build' >&2
  exit 1
fi
mkdir -p "$output/licenses"
cp "$binary" "$output/$binary"
cp COPYING.LGPLv2.1 "$output/licenses/COPYING.LGPLv2.1"
cp LICENSE.md "$output/licenses/FFmpeg-LICENSE.md"
cp "$scratch/buildconf.txt" "$output/licenses/buildconf.txt"
cp "$scratch/license.txt" "$output/licenses/license.txt"
# Accompany the binary with complete, unmodified corresponding source.
cp "$archive" "$output/licenses/ffmpeg-$version.tar.xz"
{
  printf 'FFmpeg %s\nSource: %s\nSHA-256: %s\nUnmodified upstream source; LGPL 2.1 or later.\n' "$version" "$source_url" "$source_sha256"
  printf 'Configure:'
  printf ' %s' "${configure[@]}"
  printf '\nBuild: make -j%s %s\n' "${FFMPEG_BUILD_JOBS:-2}" "$binary"
} > "$output/licenses/SOURCE.txt"
