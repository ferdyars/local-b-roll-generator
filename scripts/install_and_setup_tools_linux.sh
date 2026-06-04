#!/usr/bin/env bash
set -euo pipefail

# Script ini membantu:
# 1) Install yt-dlp dan ffmpeg via package manager (jika belum ada)
# 2) (Opsional) Setup virtualenv Python untuk faster-whisper & whisperx
# 3) Membuat wrapper CLI di folder tools/
# 4) Menyalin semua binary ke src-tauri/resources via setup_sidecars_linux.sh (belum dibuat)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$ROOT_DIR/tools"
VENVDIR="$ROOT_DIR/.venv-tools"

mkdir -p "$TOOLS_DIR"

echo "== Step 1: Install yt-dlp dan ffmpeg via package manager (jika belum ada) =="

if command -v apt >/dev/null 2>&1; then
  sudo apt update
  sudo apt install -y yt-dlp ffmpeg
elif command -v pacman >/dev/null 2>&1; then
  sudo pacman -S --needed yt-dlp ffmpeg
elif command -v dnf >/dev/null 2>&1; then
  sudo dnf install -y yt-dlp ffmpeg
else
  echo "WARNING: package manager tidak dikenali. Install yt-dlp dan ffmpeg manual."
fi

echo "Menyalin yt-dlp dan ffmpeg ke folder tools/ ..."
if command -v yt-dlp >/dev/null 2>&1; then
  cp "$(command -v yt-dlp)" "$TOOLS_DIR/yt-dlp"
  chmod +x "$TOOLS_DIR/yt-dlp"
else
  echo "WARNING: yt-dlp tidak ditemukan di PATH"
fi

if command -v ffmpeg >/dev/null 2>&1; then
  cp "$(command -v ffmpeg)" "$TOOLS_DIR/ffmpeg"
  chmod +x "$TOOLS_DIR/ffmpeg"
else
  echo "WARNING: ffmpeg tidak ditemukan di PATH"
fi

echo
echo "== Step 2 (opsional): Setup Python venv untuk faster-whisper & whisperx =="
if command -v python3 >/dev/null 2>&1; then
  if [ ! -d "$VENVDIR" ]; then
    python3 -m venv "$VENVDIR"
  fi
  # shellcheck disable=SC1090
  source "$VENVDIR/bin/activate"
  pip install --upgrade pip
  pip install faster-whisper whisperx

  echo "Membuat wrapper CLI faster-whisper dan whisperx-align di tools/ ..."

  cat > "$TOOLS_DIR/faster-whisper" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENVDIR="$ROOT_DIR/.venv-tools"

AUDIO="$1"
LANG="$2"
MODE="$3"        # "sentence" / "word"
MODEL_DIR="$4"   # path model faster-whisper

source "$VENVDIR/bin/activate"

python - "$AUDIO" "$LANG" "$MODE" "$MODEL_DIR" << 'PYCODE'
import sys, json
from faster_whisper import WhisperModel

audio_path, lang, mode, model_dir = sys.argv[1:5]

model = WhisperModel(model_dir, device="cpu")

segments, _ = model.transcribe(
    audio_path,
    language=None if lang == "auto" else lang,
    beam_size=5,
    word_timestamps=False,
)

out_segments = []
idx = 1
for seg in segments:
    text = (seg.text or "").strip()
    if not text:
        continue
    out_segments.append({
        "index": idx,
        "start_ms": int(seg.start * 1000),
        "end_ms": int(seg.end * 1000),
        "text": text,
    })
    idx += 1

print(json.dumps({ "segments": out_segments }, ensure_ascii=False))
PYCODE
EOF

  cat > "$TOOLS_DIR/whisperx-align" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENVDIR="$ROOT_DIR/.venv-tools"

AUDIO="$1"
LANG="$2"

source "$VENVDIR/bin/activate"

# TODO: ganti stub ini dengan implementasi align WhisperX yang sebenarnya.
python - "$AUDIO" "$LANG" << 'PYCODE'
import sys, json

data = json.load(sys.stdin)
print(json.dumps(data, ensure_ascii=False))
PYCODE
EOF

  chmod +x "$TOOLS_DIR/faster-whisper" "$TOOLS_DIR/whisperx-align"
else
  echo "python3 tidak ditemukan; lewati setup faster-whisper dan whisperx-align."
fi

echo
echo "Catatan: script setup sidecar khusus Linux (copy dari tools/ ke resources/) belum dibuat."
echo "Di CI, kamu bisa langsung meng-copy tools/* ke src-tauri/resources/ dengan nama:"
echo "  yt-dlp-linux, ffmpeg-linux, faster-whisper-linux, whisperx-align-linux"

