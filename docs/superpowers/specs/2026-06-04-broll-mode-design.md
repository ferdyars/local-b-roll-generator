# B-Roll Mode — Design Spec

**Date:** 2026-06-04
**Status:** Approved direction (Approach A — common cutaway B-roll)
**Scope:** Add a B-Roll feature to the existing `local-subtitle-generator` Tauri app.

## One-line summary

A new **B-Roll** mode that takes a transcribed video plus a tagged local clip
library, suggests matching clips per transcript segment via keyword matching,
lets the user approve/place one clip per segment on a segment timeline, and
renders a final MP4 with **cutaway** B-roll (original audio continues) using the
bundled ffmpeg sidecar.

## Goals

- Reuse the existing transcript pipeline (segments are `{ index, start_ms, end_ms, text }`).
- Fully local / offline. No network, no licensing concerns.
- Optimized for **mostly Indonesian** transcripts (Indonesian-aware keyword extraction).
- User stays in control: suggestions only, manual approval per segment.

## Non-goals (v1 — YAGNI)

- Per-clip trim / start-offset controls (Approach C — planned fast-follow).
- Picture-in-picture or full-replace-with-audio placement modes.
- Multiple B-roll tracks / overlapping clips on one segment.
- Live composited preview (v1 preview = main video player + assigned clip thumbnail).
- Stock-API, YouTube, or AI-generated clip sources.

## User flow

1. User transcribes a video (existing File or YouTube flow) → segments exist.
2. User opens the new **B-Roll** tab (enabled only when a transcript + a main
   video file are present).
3. First time: user adds one or more **library folders** of B-roll clips and
   tags each clip with comma-separated keywords. Library + tags persist.
4. App shows a list of transcript segments. Each segment row displays its text,
   timestamp, an assigned-clip slot, and a ranked strip of suggested clips
   (thumbnails) based on keyword overlap with the segment.
5. User clicks a suggestion to assign it to the segment, or skips the segment.
   Clicking the assigned slot clears/replaces it.
6. User clicks **Render** → app produces a final MP4 with cutaway B-roll.

## Architecture

### Data model

```
ClipLibrary  = { folders: Vec<String>, clips: Vec<Clip> }
Clip         = {
  id: String,            // uuid v4 (uuid crate already a dependency)
  path: String,          // absolute path to the clip file
  file_name: String,
  duration_ms: i64,
  thumbnail_path: String,// extracted JPEG in app_data_dir/broll_thumbs/
  tags: Vec<String>,     // manual, lowercased on save
  missing: bool          // set true if path no longer exists
}
```

Persisted as JSON at `app_data_dir/broll_library.json`. (JSON, not SQLite — a
personal library is small; matches the app's existing local-first simplicity.)

Supported clip extensions: `mp4, mov, mkv, webm, m4v, avi`.

### Keyword matching (Indonesian-aware)

For each `Segment`:
1. Lowercase text, tokenize on non-alphanumeric (Unicode-aware).
2. Drop tokens shorter than 3 chars.
3. Drop stopwords using a bundled **Indonesian** stopword list (plus a small
   English list, since tech/loan words appear in Indonesian content).
4. Remaining tokens = segment keywords.

Score each clip against a segment = number of segment keywords that match any of
the clip's tags (case-insensitive; a match is exact token == tag OR token is a
substring of a tag word OR vice-versa). Return top N (default 5) clips with
score > 0, sorted by score desc then by clip duration closeness to segment
duration as a tiebreaker.

Stopwords live as a static `&[&str]` in `broll/stopwords.rs`.

### Rendering (ffmpeg cutaway)

- Read main video width/height/fps/duration by parsing `ffmpeg -i <main>` stderr
  (no new sidecar — ffprobe is not bundled).
- Build a single `filter_complex`:
  - Input 0 = main video.
  - Inputs 1..N = each assigned B-roll clip.
  - For each assignment over `[start_ms, end_ms]`:
    - `scale` + `crop` (or `scale=...:force_original_aspect_ratio=increase,crop`)
      the clip to main `WxH`, `fps=<main_fps>`, `setpts` reset.
    - If clip shorter than segment → loop; if longer → trim from start.
    - `overlay=enable='between(t,<start_s>,<end_s>)'` onto the running base.
  - Chain overlays so later segments stack on the accumulated video stream.
- Audio: map **only** main video's audio stream (B-roll audio dropped).
- Encode: H.264 (`libx264`) video + AAC audio → output MP4.
- Run via `Command::new(resolve_tool(app, Tool::Ffmpeg))` following the
  `youtube.rs` pattern. Emit `broll-render-progress` events parsed from
  ffmpeg stderr `time=` against total duration.

The filter_complex builder is a **pure function** `build_filter(main_meta,
assignments) -> String` so it can be unit-tested without invoking ffmpeg.

### Rust modules (new)

- `src-tauri/src/broll/mod.rs`
- `src-tauri/src/broll/library.rs` — scan folders, extract duration + thumbnail
  (via ffmpeg), load/save `broll_library.json`.
- `src-tauri/src/broll/matching.rs` — keyword extraction, scoring, ranking.
- `src-tauri/src/broll/stopwords.rs` — Indonesian + English stopword lists.
- `src-tauri/src/broll/render.rs` — `build_filter` (pure) + ffmpeg execution.
- `src-tauri/src/commands/broll.rs` — Tauri commands (thin wrappers).

### Tauri commands

- `broll_add_folder(path) -> Vec<Clip>`
- `broll_get_library() -> ClipLibrary`
- `broll_set_clip_tags(clip_id, tags: Vec<String>) -> ()`
- `broll_remove_folder(path) -> ClipLibrary`
- `broll_suggest(segments: Vec<Segment>) -> Vec<SegmentSuggestions>`
  where `SegmentSuggestions = { segment_index, clip_ids: Vec<String> }`
- `broll_render(request) -> String`
  where `request = { main_video_path, output_path, assignments:
  Vec<{ start_ms, end_ms, clip_id }> }`

Register all in the `invoke_handler` in `lib.rs`.

### Frontend (vanilla JS, existing patterns)

- New **B-Roll** tab button + section in `src/index.html`, styled in
  `src/styles/index.css`.
- In `src/scripts/app.js`: `switchTab('broll')` support and functions:
  `loadBrollLibrary`, `renderLibraryPanel`, `handleAddFolder`, `handleEditTags`,
  `loadBrollSuggestions`, `renderSegmentAssignList`, `assignClip`, `clearAssign`,
  `handleRenderBroll`, plus a `broll-render-progress` listener.
- Thumbnails shown via Tauri asset/convertFileSrc for local files.

## Error handling

- B-Roll tab disabled with a hint when no transcript or no main video selected.
- Clip file moved/deleted → `missing: true`, shown greyed out, excluded from
  suggestions; if a missing clip is in a render's assignments, skip it and warn.
- ffmpeg metadata parse failure or render failure → surface the tail of stderr
  to the user.
- Empty assignments on render → warn and no-op (nothing to composite).
- Thumbnail extraction failure → clip still usable, generic placeholder shown.

## Testing

**Rust unit tests:**
- `matching`: keyword extraction drops Indonesian stopwords + short tokens;
  scoring ranks expected clip first; empty/no-match cases.
- `render::build_filter`: correct `filter_complex` string for 0, 1, and N
  assignments; correct `enable='between(...)'` ranges; audio mapping.

**Manual end-to-end:** small tagged library + a short transcribed video →
assign a few clips → render → verify cutaways land on the right timestamps and
original audio is preserved.

## Future (post-v1)

- Approach C: per-clip trim/start-offset + extend a clip across segments
  (data model already keyed by `start_ms/end_ms`, so this slots in).
- PiP and full-replace placement modes.
- Auto-tagging via local vision captioning.
