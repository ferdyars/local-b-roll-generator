Param()

$ErrorActionPreference = "Stop"

# Root project path
$ROOT_DIR = Split-Path -Parent $MyInvocation.MyCommand.Path
$ROOT_DIR = (Join-Path $ROOT_DIR ".." | Resolve-Path).Path
$TOOLS_DIR = Join-Path $ROOT_DIR "tools"
$RES_DIR = Join-Path $ROOT_DIR "src-tauri\resources"

New-Item -ItemType Directory -Force -Path $TOOLS_DIR | Out-Null
New-Item -ItemType Directory -Force -Path $RES_DIR | Out-Null

function Copy-Bin {
  param(
    [string]$Src,
    [string]$Dst,
    [switch]$Optional
  )

  if (-Not (Test-Path $Src)) {
    if ($Optional) {
      Write-Host "INFO: optional binary not found (skip): $Src"
    } else {
      Write-Host "WARNING: binary not found: $Src"
    }
    return
  }

  Copy-Item $Src $Dst -Force
  Write-Host "Copied: $Dst"
}

Write-Host "== Step 1: Ensure yt-dlp and ffmpeg are installed (via winget/choco/manual) =="

# Try to locate yt-dlp and ffmpeg in PATH (assumes user already installed them)
$yt = Get-Command yt-dlp.exe -ErrorAction SilentlyContinue
$ff = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue

if (-Not $yt) {
  Write-Host "WARNING: yt-dlp.exe not found in PATH. Install it first (winget/choco/manual)."
} else {
  Copy-Bin -Src $yt.Source -Dst (Join-Path $TOOLS_DIR "yt-dlp-win.exe")
}

if (-Not $ff) {
  Write-Host "WARNING: ffmpeg.exe not found in PATH. Install it first (winget/choco/manual)."
} else {
  Copy-Bin -Src $ff.Source -Dst (Join-Path $TOOLS_DIR "ffmpeg-win.exe")
}

Write-Host ""
Write-Host "== Step 2 (optional): Place Faster-Whisper and WhisperX aligner in tools\ =="
Write-Host "If you have prepared faster-whisper-win.exe and whisperx-align-win.exe, put them in:"
Write-Host "  $TOOLS_DIR"
Write-Host ""

Write-Host "== Step 3: Copy all sidecars to src-tauri\resources =="

Copy-Bin -Src (Join-Path $TOOLS_DIR "yt-dlp-win.exe")         -Dst (Join-Path $RES_DIR "yt-dlp-win.exe")
Copy-Bin -Src (Join-Path $TOOLS_DIR "ffmpeg-win.exe")         -Dst (Join-Path $RES_DIR "ffmpeg-win.exe")
Copy-Bin -Src (Join-Path $TOOLS_DIR "faster-whisper-win.exe") -Dst (Join-Path $RES_DIR "faster-whisper-win.exe") -Optional
Copy-Bin -Src (Join-Path $TOOLS_DIR "whisperx-align-win.exe") -Dst (Join-Path $RES_DIR "whisperx-align-win.exe") -Optional

Write-Host ""
Write-Host "Sidecar setup for Windows finished. To build:"
Write-Host "  cd src-tauri"
Write-Host "  cargo tauri build"

