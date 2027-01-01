#!/usr/bin/env bash
# Generate the synthetic voice fixtures with local text-to-speech (piper; espeak-ng as a fallback).
# Usage: gen.sh OUT_DIR [VOICE.onnx ...]   Writes OUT_DIR/<voice>/<id>.wav (16 kHz mono). Never records a real voice.
set -euo pipefail
out=${1:?out dir}; shift
here=$(cd "$(dirname "$0")" && pwd)
voices=("$@"); [ ${#voices[@]} -eq 0 ] && voices=(espeak)
for v in "${voices[@]}"; do
  name=$(basename "$v" .onnx); mkdir -p "$out/$name"
  python3 -c 'import json,sys; [print(c["id"]+"\t"+c["say"]) for c in json.load(open(sys.argv[1]))["clips"]]' "$here/manifest.json" |
  while IFS=$'\t' read -r id say; do
    raw="$out/$name/$id.raw.wav"
    if [ "$v" = espeak ]; then espeak-ng -v en-us -s 150 -w "$raw" "$say"
    else echo "$say" | "${PIPER:-piper}" --model "$v" --output_file "$raw" >/dev/null 2>&1; fi
    ffmpeg -loglevel error -y -i "$raw" -ar 16000 -ac 1 "$out/$name/$id.wav" && rm -f "$raw"
  done
done
