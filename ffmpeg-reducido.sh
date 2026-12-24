#!/bin/bash
# FFmpeg con solo lo que usa el Recortador. En MSYS2 (UCRT64), desde la carpeta que tiene
# ffmpeg-9.0.3, x264-stable y nv-codec-headers-n13.0.19.1.
# Paquetes: make diffutils mingw-w64-ucrt-x86_64-{gcc,nasm,pkgconf,dav1d,zlib}
set -e
B="$PWD"; P="$B/listo"; J=${J:-12}
export PKG_CONFIG_PATH="$P/lib/pkgconfig:$P/ffnvcodec"
mkdir -p "$P/ffnvcodec"

# Cabeceras de NVIDIA 13.0: valen para controladores 570 en adelante; las 13.1 piden el 610.
make -s -C nv-codec-headers-n13.0.19.1 PREFIX="$P" install

if [ ! -f "$P/lib/libx264.a" ]; then
  cd "$B/x264-stable"
  ./configure --prefix="$P" --enable-static --disable-cli --disable-opencl --bit-depth=8 --chroma-format=420 --extra-cflags="-ffunction-sections -fdata-sections"
  make -s -j"$J"; make -s install
fi

cd "$B/ffmpeg-9.0.3"
lista() { local t=$1; shift; for x in "$@"; do printf -- "--enable-%s=%s " "$t" "$x"; done; }
./configure --prefix="$P" --disable-everything --disable-autodetect --disable-doc --disable-debug --disable-network \
  --disable-ffplay --disable-ffprobe --disable-avdevice --disable-shared --enable-static \
  --enable-gpl --enable-libx264 --enable-libdav1d --enable-zlib --enable-ffnvcodec --enable-nvenc --enable-mediafoundation --enable-d3d11va \
  --disable-avx512 --disable-avx512icl --disable-fma4 --disable-xop --optflags=-O2 \
  --pkg-config-flags=--static --extra-cflags="-ffunction-sections -fdata-sections" --extra-ldflags="-static -s -Wl,--gc-sections" \
  $(lista protocol file pipe) \
  $(lista demuxer matroska mov avi mpegts mpegps mpegvideo flv asf ogg h264 hevc) \
  $(lista muxer mp4 mov matroska webm null rawvideo) \
  $(lista decoder h264 hevc libdav1d vp8 vp9 vp6 vp6a vp6f theora mpeg1video mpeg2video mpeg4 msmpeg4v1 msmpeg4v2 msmpeg4v3 \
      wmv1 wmv2 wmv3 vc1 h263 h263i flv mjpeg prores dnxhd cfhd rawvideo ffv1 huffyuv ffvhuff utvideo magicyuv lagarith hap \
      cinepak msvideo1 indeo3 indeo5 svq1 svq3 qtrle png dvvideo \
      aac aac_latm mp2float mp3float ac3 eac3 dca truehd mlp opus vorbis flac alac wmav1 wmav2 wmapro wmalossless \
      amrnb amrwb speex nellymoser adpcm_ms adpcm_ima_wav adpcm_ima_qt adpcm_swf \
      pcm_alaw pcm_mulaw pcm_bluray pcm_dvd pcm_u8 pcm_s8 pcm_s16le pcm_s16be pcm_s24le pcm_s24be pcm_s32le pcm_s32be pcm_f32le pcm_f32be pcm_f64le) \
  $(lista encoder libx264 h264_nvenc h264_mf aac rawvideo wrapped_avframe pcm_s16le) \
  --enable-parsers --enable-bsfs \
  $(lista filter scale fps amix null anull aresample aformat format trim atrim transpose hflip vflip rotate setpts asetpts)
make -s -j"$J" ffmpeg.exe
ls -l ffmpeg.exe
