#!/usr/bin/env bash
#
# Convert a fine-tuned Indonesian Whisper model (HuggingFace / PyTorch) to
# the GGML format used by whisper.cpp / whisper-rs, so it can be imported into
# Local Subtitle Generator.
#
# Default target: cahya/whisper-medium-id  (WER ~3.83 on Indonesian)
#
# Requirements (installed into a local venv by this script):
#   - python3, git, ~6 GB free disk, a few minutes
# Output:
#   - ./broll-models/ggml-medium-id.bin   <- import THIS file in the app
#
# Usage:
#   bash scripts/convert_indonesian_whisper.sh
#   HF_MODEL=cahya/whisper-small-id OUT_NAME=small-id bash scripts/convert_indonesian_whisper.sh
#
set -euo pipefail

# --- config (override via env) ------------------------------------------------
HF_MODEL="${HF_MODEL:-cahya/whisper-medium-id}"
OUT_NAME="${OUT_NAME:-medium-id}"            # final file -> ggml-${OUT_NAME}.bin
WORK_DIR="${WORK_DIR:-$(pwd)/.whisper-convert}"
OUT_DIR="${OUT_DIR:-$(pwd)/converted-models}"

echo "==> Model:        $HF_MODEL"
echo "==> Output name:  ggml-${OUT_NAME}.bin"
echo "==> Work dir:     $WORK_DIR"
echo "==> Output dir:   $OUT_DIR"

mkdir -p "$WORK_DIR" "$OUT_DIR"
cd "$WORK_DIR"

# --- 1. python venv + deps ----------------------------------------------------
if [[ ! -d venv ]]; then
  echo "==> Creating venv + installing torch/transformers/huggingface_hub..."
  python3 -m venv venv
  # shellcheck disable=SC1091
  source venv/bin/activate
  pip install --quiet --upgrade pip
  pip install --quiet "torch" "transformers" "numpy<2" "huggingface_hub"
else
  # shellcheck disable=SC1091
  source venv/bin/activate
fi

# --- 2. download the HF model -------------------------------------------------
MODEL_DIR="$WORK_DIR/hf-model"
if [[ ! -f "$MODEL_DIR/config.json" ]]; then
  echo "==> Downloading $HF_MODEL (this is the big one, several GB)..."
  python3 - "$HF_MODEL" "$MODEL_DIR" <<'PY'
import sys
from huggingface_hub import snapshot_download
model, dest = sys.argv[1], sys.argv[2]
snapshot_download(repo_id=model, local_dir=dest, local_dir_use_symlinks=False)
print("downloaded to", dest)
PY
else
  echo "==> HF model already present at $MODEL_DIR"
fi

# --- 3. clone whisper.cpp (converter) and openai/whisper (assets) -------------
if [[ ! -d whisper.cpp ]]; then
  echo "==> Cloning whisper.cpp..."
  git clone --depth 1 https://github.com/ggml-org/whisper.cpp.git
fi
if [[ ! -d whisper ]]; then
  echo "==> Cloning openai/whisper (for mel-filter + tokenizer assets)..."
  git clone --depth 1 https://github.com/openai/whisper.git
fi

# --- 4. convert HF -> GGML ----------------------------------------------------
echo "==> Converting to GGML..."
python3 whisper.cpp/models/convert-h5-to-ggml.py "$MODEL_DIR" "$WORK_DIR/whisper" "$WORK_DIR/ggml-out"

# convert-h5-to-ggml.py writes ggml-model.bin into the output dir.
SRC_BIN="$WORK_DIR/ggml-out/ggml-model.bin"
if [[ ! -f "$SRC_BIN" ]]; then
  # some versions name it differently; grab the first ggml*.bin produced
  SRC_BIN="$(find "$WORK_DIR/ggml-out" -name 'ggml*.bin' | head -1)"
fi
if [[ -z "${SRC_BIN:-}" || ! -f "$SRC_BIN" ]]; then
  echo "ERROR: conversion did not produce a ggml .bin. Check output above." >&2
  exit 1
fi

DEST_BIN="$OUT_DIR/ggml-${OUT_NAME}.bin"
cp "$SRC_BIN" "$DEST_BIN"

echo ""
echo "============================================================"
echo " DONE. Converted model:"
echo "   $DEST_BIN"
echo ""
echo " Next: open Local Subtitle Generator -> Models -> Import Model"
echo "       and choose the file above. Then pick model \"${OUT_NAME}\""
echo "       and set language to Indonesian (id)."
echo ""
echo " (Optional) To shrink it, build whisper.cpp and quantize:"
echo "   cd $WORK_DIR/whisper.cpp && cmake -B build && cmake --build build -j --target quantize"
echo "   ./build/bin/quantize \"$DEST_BIN\" \"$OUT_DIR/ggml-${OUT_NAME}-q5_0.bin\" q5_0"
echo "============================================================"
