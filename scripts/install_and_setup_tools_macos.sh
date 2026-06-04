#!/usr/bin/env bash
set -euo pipefail

# Script ini membantu:
# 1) Install yt-dlp dan ffmpeg via Homebrew (jika belum ada)
# 2) Setup virtualenv Python untuk faster-whisper & whisperx (opsional)
# 3) Membuat wrapper CLI di folder tools/
# 4) Menyalin semua binary ke src-tauri/resources via setup_sidecars_macos.sh

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$ROOT_DIR/tools"
VENVDIR="$ROOT_DIR/.venv-tools"

mkdir -p "$TOOLS_DIR"

echo "== Step 1: Install yt-dlp dan ffmpeg via Homebrew (jika belum ada) =="
if ! command -v brew >/dev/null 2>&1; then
  echo "Homebrew tidak ditemukan. Silakan install Homebrew dulu:"
  echo "  https://brew.sh/"
  exit 1
fi

if ! command -v yt-dlp >/dev/null 2>&1; then
  brew install yt-dlp
fi

if ! command -v ffmpeg >/dev/null 2>&1; then
  brew install ffmpeg
fi

echo "Menyalin yt-dlp dan ffmpeg ke folder tools/ ..."
cp "$(which yt-dlp)" "$TOOLS_DIR/yt-dlp"
cp "$(which ffmpeg)" "$TOOLS_DIR/ffmpeg"
chmod +x "$TOOLS_DIR/yt-dlp" "$TOOLS_DIR/ffmpeg"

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

python - "$AUDIO" "$LANG" << 'PYCODE'
import sys, json, torch, whisperx

audio_path, lang = sys.argv[1:3]
data = json.load(sys.stdin)
segments_in = data.get("segments", [])

device = "cuda" if torch.cuda.is_available() else "cpu"

# Jika bahasa auto, fallback ke en (WhisperX butuh kode bahasa eksplisit)
align_lang = "en" if lang == "auto" else lang

align_model, metadata = whisperx.load_align_model(
    language=align_lang,
    device=device,
)

# Konversi Segment{start_ms,end_ms,text} -> format WhisperX (detik)
whisperx_segments = [
    {
        "text": s.get("text", ""),
        "start": s.get("start_ms", 0) / 1000.0,
        "end": s.get("end_ms", 0) / 1000.0,
    }
    for s in segments_in
    if s.get("text")
]

aligned = whisperx.align(
    whisperx_segments,
    align_model,
    metadata,
    audio_path,
    device,
    return_char_alignments=False,
)

out_segments = []
idx = 1
for seg in aligned.get("segments", []):
    text = (seg.get("text") or "").strip()
    if not text:
        continue
    out_segments.append({
        "index": idx,
        "start_ms": int(seg.get("start", 0.0) * 1000),
        "end_ms": int(seg.get("end", 0.0) * 1000),
        "text": text,
    })
    idx += 1

print(json.dumps({"segments": out_segments}, ensure_ascii=False))
PYCODE
EOF

  chmod +x "$TOOLS_DIR/faster-whisper" "$TOOLS_DIR/whisperx-align"
else
  echo "python3 tidak ditemukan; lewati setup faster-whisper dan whisperx-align."
fi

echo
echo "== Step 3: Copy semua sidecar ke resources/ =="
cd "$ROOT_DIR"
./scripts/setup_sidecars_macos.sh

echo
echo "Selesai. Jalankan aplikasi dengan:"
echo "  cd src-tauri && cargo tauri dev"

