#!/usr/bin/env bash
set -euo pipefail
# Separate audio-only LGPL executable; no network, GPU or video components.
ycs_codec_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
ycs_codec_work="$ycs_codec_root/.codec-build"
ycs_codec_prefix="$ycs_codec_work/lame-install"
ycs_codec_output="$ycs_codec_root/runtime/ffmpeg"
ycs_codec_suffix=''
ycs_codec_lame_host=()
ycs_codec_ffmpeg_host=()
if [[ "$OSTYPE" == msys* || "$OSTYPE" == cygwin* ]]; then
  ycs_codec_suffix='.exe'
  ycs_codec_lame_host=(--host=x86_64-w64-mingw32)
  ycs_codec_ffmpeg_host=(--target-os=mingw32 --arch=x86_64)
fi
mkdir -p "$ycs_codec_work/downloads" "$ycs_codec_work/keys" "$ycs_codec_output/source"
chmod 700 "$ycs_codec_work/keys"
cd "$ycs_codec_work/downloads"
test -s ffmpeg-9.0.2.tar.xz || curl -fL --retry 3 https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz -o ffmpeg-9.0.2.tar.xz
test -s ffmpeg-9.0.2.tar.xz.asc || curl -fL --retry 3 https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz.asc -o ffmpeg-9.0.2.tar.xz.asc
test -s ffmpeg-devel.asc || curl -fL --retry 3 https://ffmpeg.org/ffmpeg-devel.asc -o ffmpeg-devel.asc
gpg --homedir "$ycs_codec_work/keys" --batch --no-autostart --import ffmpeg-devel.asc
ycs_codec_fingerprint=$(gpg --homedir "$ycs_codec_work/keys" --batch --with-colons --fingerprint | awk -F: '$1=="fpr" {print $10;exit}')
test "$ycs_codec_fingerprint" = FCF986EA15E6E293A5644F10B4322F04D67658D8
gpg --homedir "$ycs_codec_work/keys" --batch --verify ffmpeg-9.0.2.tar.xz.asc ffmpeg-9.0.2.tar.xz
test -s lame-3.100.tar.gz || curl -fL --retry 3 https://downloads.sourceforge.net/project/lame/lame/3.100/lame-3.100.tar.gz -o lame-3.100.tar.gz
printf '%s  %s\n' ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e lame-3.100.tar.gz | sha256sum -c -
cd "$ycs_codec_work"
tar --no-same-owner -xf downloads/lame-3.100.tar.gz
cd lame-3.100
CFLAGS='-O2 -march=x86-64 -mtune=generic' ./configure "${ycs_codec_lame_host[@]}" --prefix="$ycs_codec_prefix" --disable-shared --enable-static --disable-frontend --disable-decoder --disable-nasm --disable-gtktest
make -j2
make install
cd "$ycs_codec_work"
tar --no-same-owner -xf downloads/ffmpeg-9.0.2.tar.xz
cd ffmpeg-9.0.2
./configure "${ycs_codec_ffmpeg_host[@]}" --prefix="$ycs_codec_work/ffmpeg-install" --tempprefix="$ycs_codec_work/ffconf" --disable-everything --disable-network --disable-autodetect \
  --disable-debug --disable-doc --disable-x86asm --disable-shared --enable-static --disable-gpl --disable-nonfree \
  --disable-ffplay --disable-ffprobe --disable-avdevice --disable-swscale --enable-ffmpeg --enable-avfilter --enable-swresample \
  --enable-protocol=file,pipe --enable-demuxer=wav,flac,mp3 --enable-muxer=wav,flac,mp3,pcm_s24le \
  --enable-parser=flac,mpegaudio --enable-decoder=pcm_s16le,pcm_s24le,pcm_s32le,pcm_f32le,flac,mp3float \
  --enable-encoder=flac,libmp3lame,pcm_s24le --enable-filter=abuffer,abuffersink,anull,aformat,aresample \
  --enable-libmp3lame --extra-cflags="-I$ycs_codec_prefix/include -O2 -march=x86-64 -mtune=generic" \
  --extra-ldflags="-L$ycs_codec_prefix/lib -static -static-libgcc" --pkg-config-flags=--static
make -j2
cp "ffmpeg$ycs_codec_suffix" "$ycs_codec_output/ffmpeg$ycs_codec_suffix"
chmod 755 "$ycs_codec_output/ffmpeg$ycs_codec_suffix"
cp COPYING.LGPLv2.1 "$ycs_codec_output/FFMPEG-LICENSE.txt"
cp "$ycs_codec_work/lame-3.100/COPYING" "$ycs_codec_output/LAME-LICENSE.txt"
cp "$ycs_codec_work/downloads/ffmpeg-9.0.2.tar.xz" "$ycs_codec_work/downloads/ffmpeg-9.0.2.tar.xz.asc" "$ycs_codec_work/downloads/ffmpeg-devel.asc" "$ycs_codec_work/downloads/lame-3.100.tar.gz" "$ycs_codec_output/source/"
cp "$ycs_codec_root/scripts/build-codecs-windows.sh" "$ycs_codec_output/source/"
cp "$ycs_codec_root/docs/CODECS-NOTICE.txt" "$ycs_codec_output/"
"$ycs_codec_output/ffmpeg$ycs_codec_suffix" -version > "$ycs_codec_output/BUILD-CONFIGURATION.txt"
cd "$ycs_codec_output"
sha256sum "ffmpeg$ycs_codec_suffix" source/*.tar.* > SHA256SUMS.txt
printf '%s\n' 'Audio-only Windows codec built from verified source; generic x86-64 CPU; two build jobs; single runtime worker'
