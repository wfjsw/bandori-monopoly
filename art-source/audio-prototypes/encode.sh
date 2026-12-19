#!/bin/sh
# Encode the synthetic WAV masters as mono-preview-friendly Ogg/Opus.
set -eu
cd "$(dirname "$0")"
mkdir -p preview
python3 synth.py
for name in tap prompt event; do
  ffmpeg -hide_banner -loglevel error -y -i "${name}.wav" -ac 2 -ar 48000 -c:a libopus -b:a 48k "preview/${name}.ogg"
done
