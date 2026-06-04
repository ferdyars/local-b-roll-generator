#!/usr/bin/env bash
set -euo pipefail

# Root project path (sesuaikan kalau beda)
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$ROOT_DIR/tools"              # tempat kamu simpan binary
RES_DIR="$ROOT_DIR/src-tauri/resources"  # resources Tauri

mkdir -p "$RES_DIR"

copy_bin() {
  local src="$1"
  local dst="$2"

  if [[ ! -f "$src" ]]; then
    echo "WARNING: binary tidak ditemukan: $src"
    return
  fi

  cp "$src" "$dst"
  chmod +x "$dst"
  echo "Copied & chmod +x: $dst"
}

copy_optional_bin() {
  local src="$1"
  local dst="$2"

  if [[ ! -f "$src" ]]; then
    echo "INFO: binary opsional tidak ditemukan (skip): $src"
    return
  fi

  cp "$src" "$dst"
  chmod +x "$dst"
  echo "Copied & chmod +x (opsional): $dst"
}

# yt-dlp
copy_bin "$TOOLS_DIR/yt-dlp"              "$RES_DIR/yt-dlp-macos"

# ffmpeg
copy_bin "$TOOLS_DIR/ffmpeg"              "$RES_DIR/ffmpeg-macos"

# Faster-Whisper CLI
copy_optional_bin "$TOOLS_DIR/faster-whisper"      "$RES_DIR/faster-whisper-macos"

# WhisperX aligner CLI
copy_optional_bin "$TOOLS_DIR/whisperx-align"      "$RES_DIR/whisperx-align-macos"

echo "Sidecar setup selesai. Sekarang kamu bisa run:"
echo "  cd src-tauri && cargo tauri dev"