#!/bin/sh
# Builds a minimal static ffmpeg that can only extract audio from video files
# and encode it to MP3. Usage: build-ffmpeg.sh linux|windows
set -eu

TARGET="$1"
FFMPEG_VERSION="${FFMPEG_VERSION:-8.1.4}"
LAME_VERSION="${LAME_VERSION:-3.100}"
PREFIX=/opt/deps
SRC=/src
OUT=/out
JOBS="$(nproc)"

mkdir -p "$SRC" "$PREFIX" "$OUT"
cd "$SRC"

# Tarballs placed in sources/ by build.ps1 are used as-is; otherwise download them.
fetch() {
  if [ -f "/sources/$1" ]; then cp "/sources/$1" "$2"; else curl -fsSL --retry 5 --retry-all-errors -o "$2" "$3"; fi
}
fetch "lame-${LAME_VERSION}.tar.gz" lame.tar.gz "https://deb.debian.org/debian/pool/main/l/lame/lame_${LAME_VERSION}.orig.tar.gz"
fetch "ffmpeg-${FFMPEG_VERSION}.tar.xz" ffmpeg.tar.xz "https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VERSION}.tar.xz"
tar xzf lame.tar.gz
tar xJf ffmpeg.tar.xz

case "$TARGET" in
  linux)
    HOST_FLAGS=""
    LAME_HOST=""
    FF_CROSS=""
    EXE=ffmpeg
    ;;
  windows)
    HOST=x86_64-w64-mingw32
    LAME_HOST="--host=$HOST --build=x86_64-pc-linux-gnu"
    FF_CROSS="--arch=x86_64 --target-os=mingw32 --cross-prefix=$HOST-"
    EXE=ffmpeg.exe
    ;;
  *) echo "unknown target: $TARGET" >&2; exit 1 ;;
esac

# ---- LAME (static) ----
cd "$SRC/lame-${LAME_VERSION}"
# shellcheck disable=SC2086
./configure $LAME_HOST --prefix="$PREFIX" --disable-shared --enable-static \
  --disable-frontend --disable-decoder --enable-nasm CFLAGS="-O2"
make -j"$JOBS"
make install

# ---- ffmpeg (minimal) ----
# MPEG-PS can leave PES types unknown; raw probes prevent video payloads being read as audio.
DEMUXERS="mov matroska avi flv live_flv mpegts mpegps mpegvideo h264 hevc m4v \
  av1 mjpeg_2000 evc vvc aptx loas dvbsub dvbtxt asf \
  wtv ogg rm mxf dv nut \
  wav w64 aiff caf mp3 aac ac3 eac3 flac dts truehd amr ape wv tta mpc mpc8 xwma"

DECODERS="aac aac_fixed aac_latm mp1 mp1float mp2 mp2float mp3 mp3float \
  mp3adu mp3adufloat mp3on4 mp3on4float ac3 ac3_fixed eac3 dca truehd mlp \
  opus vorbis flac alac ape wavpack tta mpc7 mpc8 \
  wmav1 wmav2 wmapro wmalossless wmavoice \
  amrnb amrwb cook ra_144 ra_288 sipr atrac3 atrac3p ralf \
  gsm gsm_ms qdm2 qdmc nellymoser speex g723_1 g729 dvaudio s302m \
  adpcm_ms adpcm_ima_wav adpcm_ima_qt adpcm_g726 adpcm_swf \
  pcm_s8 pcm_u8 pcm_s16le pcm_s16be pcm_s16le_planar pcm_s24le pcm_s24be \
  pcm_s32le pcm_s32be pcm_f32le pcm_f32be pcm_f64le pcm_f64be \
  pcm_alaw pcm_mulaw pcm_bluray pcm_dvd pcm_s24daud"

PARSERS="mpegvideo aac aac_latm ac3 dca flac mlp mpegaudio opus vorbis cook gsm amr \
  sipr dvaudio g723_1 g729 xma"

FILTERS="abuffer abuffersink aformat aresample anull atrim"

FLAGS=""
for x in $DEMUXERS; do FLAGS="$FLAGS --enable-demuxer=$x"; done
for x in $DECODERS; do FLAGS="$FLAGS --enable-decoder=$x"; done
for x in $PARSERS;  do FLAGS="$FLAGS --enable-parser=$x"; done
for x in $FILTERS;  do FLAGS="$FLAGS --enable-filter=$x"; done

cd "$SRC/ffmpeg-${FFMPEG_VERSION}"
# shellcheck disable=SC2086
./configure $FF_CROSS \
  --prefix="$SRC/ffmpeg-install" \
  --disable-everything --disable-autodetect --disable-doc --disable-debug \
  --disable-ffplay --disable-ffprobe --disable-network \
  --disable-swscale --disable-avdevice \
  --enable-small --enable-static --disable-shared \
  --enable-libmp3lame --enable-encoder=libmp3lame --enable-muxer=mp3 \
  --enable-protocol=file --enable-protocol=pipe \
  $FLAGS \
  --pkg-config-flags=--static \
  --extra-cflags="-I$PREFIX/include" \
  --extra-ldflags="-L$PREFIX/lib -static -static-libgcc" \
  > "$OUT/configure-$TARGET.log" 2>&1 || { cat "$OUT/configure-$TARGET.log"; tail -n 50 ffbuild/config.log; exit 1; }
cat "$OUT/configure-$TARGET.log"

make -j"$JOBS"

case "$TARGET" in
  linux)   strip ffmpeg; cp ffmpeg "$OUT/$EXE" ;;
  windows) x86_64-w64-mingw32-strip ffmpeg.exe; cp ffmpeg.exe "$OUT/$EXE" ;;
esac
ls -l "$OUT"
