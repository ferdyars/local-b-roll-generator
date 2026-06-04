# B-Roll Mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a B-Roll mode to `local-subtitle-generator` that suggests local clips per transcript segment (Indonesian-aware keyword matching), lets the user assign one clip per segment, and renders a cutaway-B-roll MP4 via the bundled ffmpeg.

**Architecture:** New Rust `broll` module (pure logic: stopwords, keyword matching, ffmpeg filter builder, metadata parser — all unit-tested) plus a thin `commands/broll.rs` Tauri layer. Library + tags persist as JSON in `app_data_dir/broll_library.json`; thumbnails are ffmpeg-extracted JPEGs returned to the UI as base64 `data:` URIs (CSP is `null`, no asset-protocol config). The render is a cutaway: each assigned clip is scaled/cropped to the main video frame and `overlay`-ed for its segment's time range while the main audio is kept.

**Tech Stack:** Rust, Tauri 2, whisper `Segment` type, bundled ffmpeg sidecar, vanilla JS frontend (`window.__TAURI__`).

**Scope (v1):** local library + manual tags + keyword suggestions + per-segment assignment + cutaway render. **Out of v1** (documented in spec): per-clip trim/offset, PiP/full-replace modes, live in-app video preview (preview = per-segment thumbnails only), clip looping when shorter than its segment (a short clip covers only part of the segment).

**Spec:** `docs/superpowers/specs/2026-06-04-broll-mode-design.md`

---

## File Structure

**Create:**
- `src-tauri/src/broll/mod.rs` — module declarations + shared types (`Clip`, `ClipLibrary`, `SegmentSuggestions`, `AssignmentInput`, `BrollRenderRequest`).
- `src-tauri/src/broll/stopwords.rs` — Indonesian + English stopword set + `is_stopword`.
- `src-tauri/src/broll/matching.rs` — `extract_keywords`, `score`, `suggest`.
- `src-tauri/src/broll/render.rs` — `FilterAssignment`, `build_filter_complex`, `final_video_label`.
- `src-tauri/src/broll/library.rs` — `MediaMeta`, `parse_ffmpeg_metadata`, folder scan, thumbnail, JSON load/save.
- `src-tauri/src/commands/broll.rs` — Tauri commands.

**Modify:**
- `src-tauri/Cargo.toml` — add `base64` dependency.
- `src-tauri/src/lib.rs` — add `pub mod broll;`.
- `src-tauri/src/commands/mod.rs` — add `pub mod broll;`.
- `src-tauri/src/commands/folders.rs` — add generic `open_path` reveal command.
- `src-tauri/src/main.rs` — register new commands in `generate_handler!`.
- `src/index.html` — B-Roll tab button + section.
- `src/styles/index.css` — B-Roll styles.
- `src/scripts/app.js` — B-Roll state, functions, event wiring, progress listener.

---

## Task 1: base64 dependency

**Files:**
- Modify: `src-tauri/Cargo.toml`

- [ ] **Step 1: Add the dependency**

In `src-tauri/Cargo.toml`, under `[dependencies]`, add after the `uuid` line:

```toml
base64 = "0.22"
```

- [ ] **Step 2: Verify it resolves**

Run: `cargo build --manifest-path src-tauri/Cargo.toml 2>&1 | tail -5`
Expected: builds (downloads `base64`), no errors.

- [ ] **Step 3: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "chore: add base64 dependency for broll thumbnails"
```

---

## Task 2: Stopwords

**Files:**
- Create: `src-tauri/src/broll/stopwords.rs`
- Create: `src-tauri/src/broll/mod.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: Create the module file with the stopword set and a failing test**

Create `src-tauri/src/broll/stopwords.rs`:

```rust
/// Common Indonesian + English stopwords. Lowercased. Used to drop
/// non-informative tokens before keyword matching.
const STOPWORDS: &[&str] = &[
    // Indonesian
    "yang", "untuk", "pada", "dengan", "adalah", "ini", "itu", "dan", "atau",
    "dari", "ke", "di", "kita", "kami", "kamu", "saya", "aku", "mereka", "dia",
    "akan", "sudah", "telah", "masih", "juga", "tidak", "bukan", "ada", "saja",
    "agar", "supaya", "karena", "sehingga", "jadi", "kalau", "jika", "maka",
    "tetapi", "tapi", "namun", "serta", "oleh", "dalam", "antara", "sebagai",
    "bisa", "dapat", "harus", "boleh", "mau", "ingin", "lebih", "sangat",
    "sekali", "banyak", "semua", "setiap", "para", "buat", "biar", "lah", "kah",
    "pun", "yaitu", "yakni", "begitu", "gitu", "gini", "nya", "kan", "deh",
    "dong", "sih", "kok", "nih", "tuh", "aja", "udah", "gak", "nggak", "enggak",
    // English
    "the", "a", "an", "and", "or", "but", "of", "to", "in", "on", "for", "with",
    "is", "are", "was", "were", "be", "been", "this", "that", "these", "those",
    "it", "we", "you", "they", "he", "she", "i", "as", "at", "by", "from",
    "will", "would", "can", "could", "should", "do", "does", "did", "not", "no",
];

/// True when `word` (compared case-insensitively) is a stopword.
pub fn is_stopword(word: &str) -> bool {
    let lower = word.to_lowercase();
    STOPWORDS.contains(&lower.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_indonesian_stopwords_case_insensitively() {
        assert!(is_stopword("yang"));
        assert!(is_stopword("YANG"));
        assert!(is_stopword("Dengan"));
    }

    #[test]
    fn detects_english_stopwords() {
        assert!(is_stopword("the"));
        assert!(is_stopword("AND"));
    }

    #[test]
    fn content_words_are_not_stopwords() {
        assert!(!is_stopword("jakarta"));
        assert!(!is_stopword("mobil"));
        assert!(!is_stopword("ocean"));
    }
}
```

- [ ] **Step 2: Create `src-tauri/src/broll/mod.rs`**

```rust
pub mod stopwords;
```

- [ ] **Step 3: Register the module in `src-tauri/src/lib.rs`**

Add this line after `pub mod audio;`:

```rust
pub mod broll;
```

- [ ] **Step 4: Run the tests, expect PASS**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib stopwords 2>&1 | tail -15`
Expected: 3 passed.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/broll/ src-tauri/src/lib.rs
git commit -m "feat(broll): add Indonesian+English stopword set"
```

---

## Task 3: Shared types

**Files:**
- Modify: `src-tauri/src/broll/mod.rs`

- [ ] **Step 1: Add the shared types to `src-tauri/src/broll/mod.rs`**

Replace the file contents with:

```rust
pub mod stopwords;

use serde::{Deserialize, Serialize};

/// A single B-roll clip in the library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub path: String,
    pub file_name: String,
    pub duration_ms: i64,
    pub width: u32,
    pub height: u32,
    pub tags: Vec<String>,
    /// True if `path` no longer exists on disk.
    pub missing: bool,
    /// "data:image/jpeg;base64,..." or "" when no thumbnail.
    pub thumbnail_data_uri: String,
}

/// The persisted clip library.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipLibrary {
    pub folders: Vec<String>,
    pub clips: Vec<Clip>,
}

/// Ranked clip suggestions for one transcript segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentSuggestions {
    pub segment_index: usize,
    pub clip_ids: Vec<String>,
}

/// One user-approved B-roll placement, sent from the frontend.
#[derive(Debug, Clone, Deserialize)]
pub struct AssignmentInput {
    pub start_ms: i64,
    pub end_ms: i64,
    pub clip_id: String,
}

/// A render request from the frontend.
#[derive(Debug, Clone, Deserialize)]
pub struct BrollRenderRequest {
    pub main_video_path: String,
    pub output_path: String,
    pub assignments: Vec<AssignmentInput>,
}
```

- [ ] **Step 2: Verify it compiles**

Run: `cargo build --manifest-path src-tauri/Cargo.toml 2>&1 | tail -5`
Expected: builds with no errors (unused-warnings are OK at this stage).

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/broll/mod.rs
git commit -m "feat(broll): add shared library/suggestion/render types"
```

---

## Task 4: Keyword matching

**Files:**
- Create: `src-tauri/src/broll/matching.rs`
- Modify: `src-tauri/src/broll/mod.rs`

- [ ] **Step 1: Create `src-tauri/src/broll/matching.rs` with functions and failing tests**

```rust
use crate::broll::stopwords::is_stopword;
use crate::broll::{Clip, SegmentSuggestions};
use crate::whisper::engine::Segment;

/// Extract content keywords from a segment of text:
/// lowercase, split on non-alphanumeric, keep tokens >= 3 chars, drop
/// stopwords, dedup while preserving first-seen order.
pub fn extract_keywords(text: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        if raw.chars().count() < 3 {
            continue;
        }
        let token = raw.to_lowercase();
        if is_stopword(&token) {
            continue;
        }
        if !seen.contains(&token) {
            seen.push(token);
        }
    }
    seen
}

/// Score a clip's tags against a set of segment keywords. Each keyword can
/// contribute at most 1 point. A keyword matches a tag when either is a
/// substring of the other (case-insensitive); tags are assumed lowercased.
pub fn score(keywords: &[String], tags: &[String]) -> u32 {
    let mut total = 0u32;
    for kw in keywords {
        let matched = tags.iter().any(|tag| {
            let tag = tag.to_lowercase();
            tag == *kw || tag.contains(kw.as_str()) || kw.contains(tag.as_str())
        });
        if matched {
            total += 1;
        }
    }
    total
}

/// Build ranked suggestions (top `top_n` clip ids, score > 0) for each segment.
/// Missing clips are excluded. Ties are broken by smaller duration difference
/// to the segment, then by clip id for determinism.
pub fn suggest(segments: &[Segment], clips: &[Clip], top_n: usize) -> Vec<SegmentSuggestions> {
    segments
        .iter()
        .map(|seg| {
            let keywords = extract_keywords(&seg.text);
            let seg_dur = (seg.end_ms - seg.start_ms).max(0);

            let mut scored: Vec<(&Clip, u32)> = clips
                .iter()
                .filter(|c| !c.missing)
                .map(|c| (c, score(&keywords, &c.tags)))
                .filter(|(_, s)| *s > 0)
                .collect();

            scored.sort_by(|(ca, sa), (cb, sb)| {
                sb.cmp(sa)
                    .then_with(|| {
                        let da = (ca.duration_ms - seg_dur).abs();
                        let db = (cb.duration_ms - seg_dur).abs();
                        da.cmp(&db)
                    })
                    .then_with(|| ca.id.cmp(&cb.id))
            });

            SegmentSuggestions {
                segment_index: seg.index,
                clip_ids: scored.into_iter().take(top_n).map(|(c, _)| c.id.clone()).collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(id: &str, duration_ms: i64, tags: &[&str]) -> Clip {
        Clip {
            id: id.to_string(),
            path: format!("/clips/{id}.mp4"),
            file_name: format!("{id}.mp4"),
            duration_ms,
            width: 1920,
            height: 1080,
            tags: tags.iter().map(|t| t.to_string()).collect(),
            missing: false,
            thumbnail_data_uri: String::new(),
        }
    }

    fn seg(index: usize, start_ms: i64, end_ms: i64, text: &str) -> Segment {
        Segment { index, start_ms, end_ms, text: text.to_string() }
    }

    #[test]
    fn extract_keywords_drops_stopwords_and_short_tokens() {
        let kws = extract_keywords("Ini mobil di jalan Jakarta");
        // "ini", "di" dropped (stopword); none < 3 chars except "di".
        assert_eq!(kws, vec!["mobil", "jalan", "jakarta"]);
    }

    #[test]
    fn extract_keywords_dedups_preserving_order() {
        let kws = extract_keywords("mobil mobil jakarta");
        assert_eq!(kws, vec!["mobil", "jakarta"]);
    }

    #[test]
    fn score_counts_each_keyword_once() {
        let kws = vec!["jakarta".to_string(), "mobil".to_string()];
        let tags = vec!["jakarta".to_string(), "kota".to_string()];
        assert_eq!(score(&kws, &tags), 1);
    }

    #[test]
    fn score_matches_substring_both_directions() {
        let kws = vec!["jalanan".to_string()];
        let tags = vec!["jalan".to_string()]; // tag is substring of keyword
        assert_eq!(score(&kws, &tags), 1);
    }

    #[test]
    fn suggest_ranks_higher_score_first_and_skips_zero() {
        let segs = vec![seg(1, 0, 3000, "mobil di jalan jakarta")];
        let clips = vec![
            clip("a", 3000, &["jakarta", "jalan"]), // score 2
            clip("b", 3000, &["mobil"]),            // score 1
            clip("c", 3000, &["pantai"]),           // score 0 -> excluded
        ];
        let out = suggest(&segs, &clips, 5);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].segment_index, 1);
        assert_eq!(out[0].clip_ids, vec!["a", "b"]);
    }

    #[test]
    fn suggest_excludes_missing_clips() {
        let segs = vec![seg(1, 0, 3000, "jakarta")];
        let mut c = clip("a", 3000, &["jakarta"]);
        c.missing = true;
        let out = suggest(&segs, &[c], 5);
        assert!(out[0].clip_ids.is_empty());
    }

    #[test]
    fn suggest_respects_top_n() {
        let segs = vec![seg(1, 0, 3000, "jakarta")];
        let clips = vec![
            clip("a", 3000, &["jakarta"]),
            clip("b", 3000, &["jakarta"]),
            clip("c", 3000, &["jakarta"]),
        ];
        let out = suggest(&segs, &clips, 2);
        assert_eq!(out[0].clip_ids.len(), 2);
    }
}
```

- [ ] **Step 2: Register the module in `src-tauri/src/broll/mod.rs`**

Add after `pub mod stopwords;`:

```rust
pub mod matching;
```

- [ ] **Step 3: Run tests, expect PASS**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib matching 2>&1 | tail -20`
Expected: 7 passed.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/broll/matching.rs src-tauri/src/broll/mod.rs
git commit -m "feat(broll): add keyword extraction, scoring, and suggestions"
```

---

## Task 5: ffmpeg filter builder (render logic)

**Files:**
- Create: `src-tauri/src/broll/render.rs`
- Modify: `src-tauri/src/broll/mod.rs`

- [ ] **Step 1: Create `src-tauri/src/broll/render.rs` with the pure filter builder and tests**

```rust
/// One assignment positioned for ffmpeg: `input_index` is the clip's `-i`
/// position (0 is the main video, so clips start at 1). Times are in seconds
/// on the main-video timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterAssignment {
    pub input_index: usize,
    pub start_s: f64,
    pub end_s: f64,
}

/// The output video label to `-map` after the filter chain. With no
/// assignments the main video stream `0:v` is used directly.
pub fn final_video_label(n_assignments: usize) -> String {
    if n_assignments == 0 {
        "0:v".to_string()
    } else {
        format!("[v{}]", n_assignments - 1)
    }
}

/// Build the `-filter_complex` string for a cutaway render. Each clip is
/// scaled+cropped to WxH at `fps`, time-shifted so it plays during its
/// segment, and overlaid onto the running base for `[start_s, end_s]`. Returns
/// an empty string when there are no assignments (caller then skips
/// `-filter_complex` and maps `0:v` directly).
pub fn build_filter_complex(
    width: u32,
    height: u32,
    fps: &str,
    assignments: &[FilterAssignment],
) -> String {
    if assignments.is_empty() {
        return String::new();
    }

    let mut parts: Vec<String> = Vec::new();

    // Prepare each clip: [N:v] -> [bK]
    for (k, a) in assignments.iter().enumerate() {
        parts.push(format!(
            "[{idx}:v]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1,fps={fps},setpts=PTS-STARTPTS+{start:.3}/TB[b{k}]",
            idx = a.input_index, w = width, h = height, fps = fps, start = a.start_s, k = k,
        ));
    }

    // Chain overlays: base starts at [0:v], each step -> [vK]
    let mut prev = "[0:v]".to_string();
    for (k, a) in assignments.iter().enumerate() {
        parts.push(format!(
            "{prev}[b{k}]overlay=enable='between(t,{start:.3},{end:.3})':eof_action=pass[v{k}]",
            prev = prev, k = k, start = a.start_s, end = a.end_s,
        ));
        prev = format!("[v{k}]");
    }

    parts.join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_assignments_produce_empty_filter() {
        assert_eq!(build_filter_complex(1920, 1080, "30", &[]), "");
        assert_eq!(final_video_label(0), "0:v");
    }

    #[test]
    fn single_assignment_builds_prep_and_overlay() {
        let a = vec![FilterAssignment { input_index: 1, start_s: 5.0, end_s: 8.0 }];
        let fc = build_filter_complex(1920, 1080, "30", &a);
        assert_eq!(
            fc,
            "[1:v]scale=1920:1080:force_original_aspect_ratio=increase,crop=1920:1080,setsar=1,fps=30,setpts=PTS-STARTPTS+5.000/TB[b0];[0:v][b0]overlay=enable='between(t,5.000,8.000)':eof_action=pass[v0]"
        );
        assert_eq!(final_video_label(1), "[v0]");
    }

    #[test]
    fn multiple_assignments_chain_overlays() {
        let a = vec![
            FilterAssignment { input_index: 1, start_s: 1.0, end_s: 2.0 },
            FilterAssignment { input_index: 2, start_s: 3.0, end_s: 4.5 },
        ];
        let fc = build_filter_complex(1280, 720, "25", &a);
        assert!(fc.contains("[b0]"));
        assert!(fc.contains("[b1]"));
        assert!(fc.contains("[0:v][b0]overlay=enable='between(t,1.000,2.000)':eof_action=pass[v0]"));
        assert!(fc.contains("[v0][b1]overlay=enable='between(t,3.000,4.500)':eof_action=pass[v1]"));
        assert_eq!(final_video_label(2), "[v1]");
    }
}
```

- [ ] **Step 2: Register the module in `src-tauri/src/broll/mod.rs`**

Add after `pub mod matching;`:

```rust
pub mod render;
```

- [ ] **Step 3: Run tests, expect PASS**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib render 2>&1 | tail -15`
Expected: 3 passed.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/broll/render.rs src-tauri/src/broll/mod.rs
git commit -m "feat(broll): add cutaway filter_complex builder"
```

---

## Task 6: ffmpeg metadata parser

**Files:**
- Create: `src-tauri/src/broll/library.rs`
- Modify: `src-tauri/src/broll/mod.rs`

- [ ] **Step 1: Create `src-tauri/src/broll/library.rs` with the metadata parser and tests**

(Only the parser + tests in this task; scan/thumbnail/persistence are added in Task 7.)

```rust
/// Video metadata extracted from `ffmpeg -i <file>` stderr.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaMeta {
    pub duration_ms: i64,
    pub width: u32,
    pub height: u32,
    pub fps: String,
}

/// Parse `ffmpeg -i` stderr for duration, frame size, and fps.
/// Returns None if duration or frame size cannot be found.
pub fn parse_ffmpeg_metadata(stderr: &str) -> Option<MediaMeta> {
    let duration_ms = parse_duration_ms(stderr)?;
    let (width, height) = parse_dimensions(stderr)?;
    let fps = parse_fps(stderr).unwrap_or_else(|| "30".to_string());
    Some(MediaMeta { duration_ms, width, height, fps })
}

fn parse_duration_ms(stderr: &str) -> Option<i64> {
    // Looks for "Duration: 00:01:23.45"
    let idx = stderr.find("Duration:")?;
    let rest = &stderr[idx + "Duration:".len()..];
    let token = rest.trim_start().split(',').next()?.trim();
    let mut parts = token.split(':');
    let h: i64 = parts.next()?.trim().parse().ok()?;
    let m: i64 = parts.next()?.trim().parse().ok()?;
    let s_part = parts.next()?.trim();
    let mut sp = s_part.split('.');
    let secs: i64 = sp.next()?.parse().ok()?;
    let frac = sp.next().unwrap_or("0");
    // frac is centiseconds (2 digits); pad/truncate to ms.
    let frac_ms: i64 = format!("{:0<3}", frac).get(..3)?.parse().ok()?;
    Some(((h * 3600 + m * 60 + secs) * 1000) + frac_ms)
}

fn parse_dimensions(stderr: &str) -> Option<(u32, u32)> {
    // Find a "Video:" line, then the first WxH token on it.
    for line in stderr.lines().filter(|l| l.contains("Video:")) {
        for token in line.split(|c: char| c == ' ' || c == ',') {
            if let Some((w, h)) = token.split_once('x') {
                if let (Ok(w), Ok(h)) = (w.trim().parse::<u32>(), h.trim().parse::<u32>()) {
                    if w >= 16 && h >= 16 {
                        return Some((w, h));
                    }
                }
            }
        }
    }
    None
}

fn parse_fps(stderr: &str) -> Option<String> {
    let idx = stderr.find(" fps")?;
    let before = &stderr[..idx];
    let start = before.rfind(|c: char| c == ',' || c == '(')? + 1;
    let token = before[start..].trim();
    if token.parse::<f64>().is_ok() {
        Some(token.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "  Duration: 00:01:23.45, start: 0.000000, bitrate: 1200 kb/s\n    Stream #0:0(und): Video: h264 (High), yuv420p, 1920x1080 [SAR 1:1 DAR 16:9], 1200 kb/s, 30 fps, 30 tbr, 90k tbn";

    #[test]
    fn parses_full_metadata() {
        let meta = parse_ffmpeg_metadata(SAMPLE).unwrap();
        assert_eq!(meta.duration_ms, 83_450);
        assert_eq!(meta.width, 1920);
        assert_eq!(meta.height, 1080);
        assert_eq!(meta.fps, "30");
    }

    #[test]
    fn parses_fractional_fps() {
        let s = "  Duration: 00:00:10.00,\n  Video: h264, 1280x720, 29.97 fps,";
        let meta = parse_ffmpeg_metadata(s).unwrap();
        assert_eq!(meta.fps, "29.97");
        assert_eq!((meta.width, meta.height), (1280, 720));
    }

    #[test]
    fn returns_none_without_duration() {
        assert!(parse_ffmpeg_metadata("Video: h264, 1920x1080, 30 fps").is_none());
    }

    #[test]
    fn defaults_fps_when_absent() {
        let s = "  Duration: 00:00:05.00,\n  Video: h264, 640x480,";
        assert_eq!(parse_ffmpeg_metadata(s).unwrap().fps, "30");
    }
}
```

- [ ] **Step 2: Register the module in `src-tauri/src/broll/mod.rs`**

Add after `pub mod render;`:

```rust
pub mod library;
```

- [ ] **Step 3: Run tests, expect PASS**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib library 2>&1 | tail -15`
Expected: 4 passed.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/broll/library.rs src-tauri/src/broll/mod.rs
git commit -m "feat(broll): add ffmpeg metadata parser"
```

---

## Task 7: Library scan, thumbnails, persistence

**Files:**
- Modify: `src-tauri/src/broll/library.rs`

These functions call ffmpeg and the filesystem (no unit tests; verified via the command-layer manual test in Task 9).

- [ ] **Step 1: Append helpers to `src-tauri/src/broll/library.rs`**

Add these imports at the very top of the file (above `MediaMeta`):

```rust
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine;
use uuid::Uuid;

use crate::broll::{Clip, ClipLibrary};
```

Then append at the end of the file (before `#[cfg(test)]`):

```rust
const VIDEO_EXTS: &[&str] = &["mp4", "mov", "mkv", "webm", "m4v", "avi"];

fn library_json_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("broll_library.json")
}

fn thumbs_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("broll_thumbs")
}

/// Load the persisted library; returns an empty library if none exists.
pub fn load_library(app_data_dir: &Path) -> ClipLibrary {
    let path = library_json_path(app_data_dir);
    match std::fs::read_to_string(&path) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => ClipLibrary::default(),
    }
}

/// Persist the library as JSON.
pub fn save_library(app_data_dir: &Path, library: &ClipLibrary) -> Result<(), String> {
    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Failed to create app data dir: {e}"))?;
    let json = serde_json::to_string_pretty(library)
        .map_err(|e| format!("Failed to serialize library: {e}"))?;
    std::fs::write(library_json_path(app_data_dir), json)
        .map_err(|e| format!("Failed to write library: {e}"))
}

/// Read media metadata for a file by parsing `ffmpeg -i` stderr.
pub fn probe_media(ffmpeg: &Path, file_path: &str) -> Option<MediaMeta> {
    let output = Command::new(ffmpeg)
        .arg("-hide_banner")
        .arg("-i")
        .arg(file_path)
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_ffmpeg_metadata(&stderr)
}

/// Extract a thumbnail JPEG into `thumbs_dir/<clip_id>.jpg` and return it as a
/// base64 data URI. Returns "" on failure.
pub fn make_thumbnail(
    ffmpeg: &Path,
    app_data_dir: &Path,
    clip_id: &str,
    file_path: &str,
    duration_ms: i64,
) -> String {
    let dir = thumbs_dir(app_data_dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return String::new();
    }
    let out = dir.join(format!("{clip_id}.jpg"));
    let seek = (duration_ms as f64 / 2000.0).max(0.0); // mid-point in seconds

    let status = Command::new(ffmpeg)
        .arg("-y")
        .arg("-ss")
        .arg(format!("{seek:.3}"))
        .arg("-i")
        .arg(file_path)
        .arg("-frames:v")
        .arg("1")
        .arg("-vf")
        .arg("scale=320:-1")
        .arg(out.to_string_lossy().to_string())
        .status();

    if !matches!(status, Ok(s) if s.success()) {
        return String::new();
    }
    match std::fs::read(&out) {
        Ok(bytes) => {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            format!("data:image/jpeg;base64,{b64}")
        }
        Err(_) => String::new(),
    }
}

/// Scan a folder (non-recursive into one level) for video files and return new
/// `Clip`s. Clips whose path already exists in `existing` are skipped.
pub fn scan_folder(
    ffmpeg: &Path,
    app_data_dir: &Path,
    folder: &str,
    existing: &[Clip],
) -> Vec<Clip> {
    let mut clips = Vec::new();
    let entries = match std::fs::read_dir(folder) {
        Ok(e) => e,
        Err(_) => return clips,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase());
        if !ext.map(|e| VIDEO_EXTS.contains(&e.as_str())).unwrap_or(false) {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        if existing.iter().any(|c| c.path == path_str) {
            continue;
        }
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let id = Uuid::new_v4().to_string();
        let meta = probe_media(ffmpeg, &path_str).unwrap_or(MediaMeta {
            duration_ms: 0,
            width: 0,
            height: 0,
            fps: "30".to_string(),
        });
        let thumb = make_thumbnail(ffmpeg, app_data_dir, &id, &path_str, meta.duration_ms);
        clips.push(Clip {
            id,
            path: path_str,
            file_name,
            duration_ms: meta.duration_ms,
            width: meta.width,
            height: meta.height,
            tags: Vec::new(),
            missing: false,
            thumbnail_data_uri: thumb,
        });
    }
    clips
}

/// Mark clips whose files no longer exist as `missing`.
pub fn refresh_missing(library: &mut ClipLibrary) {
    for clip in &mut library.clips {
        clip.missing = !Path::new(&clip.path).exists();
    }
}
```

- [ ] **Step 2: Verify it compiles**

Run: `cargo build --manifest-path src-tauri/Cargo.toml 2>&1 | tail -10`
Expected: builds with no errors.

- [ ] **Step 3: Re-run the parser tests to confirm nothing broke**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib library 2>&1 | tail -10`
Expected: 4 passed.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/broll/library.rs
git commit -m "feat(broll): add folder scan, thumbnails, and JSON persistence"
```

---

## Task 8: `open_path` reveal command

**Files:**
- Modify: `src-tauri/src/commands/folders.rs`

- [ ] **Step 1: Append a generic open command to `src-tauri/src/commands/folders.rs`**

Add at the end of the file:

```rust
/// Reveal/open an arbitrary file or folder path in the OS file manager.
#[tauri::command]
pub async fn open_path(path: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open path: {}", e))?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg("/select,")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open path: {}", e))?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        // xdg-open can't select; open the parent directory.
        let parent = std::path::Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(path.clone());
        Command::new("xdg-open")
            .arg(&parent)
            .spawn()
            .map_err(|e| format!("Failed to open path: {}", e))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err("Unsupported platform".to_string())
}
```

- [ ] **Step 2: Verify it compiles**

Run: `cargo build --manifest-path src-tauri/Cargo.toml 2>&1 | tail -5`
Expected: builds with no errors.

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/commands/folders.rs
git commit -m "feat: add open_path reveal command"
```

---

## Task 9: Tauri command layer

**Files:**
- Create: `src-tauri/src/commands/broll.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/main.rs`

- [ ] **Step 1: Create `src-tauri/src/commands/broll.rs`**

```rust
use tauri::{AppHandle, Emitter, Manager};

use crate::broll::library;
use crate::broll::matching;
use crate::broll::render::{build_filter_complex, final_video_label, FilterAssignment};
use crate::broll::{ClipLibrary, SegmentSuggestions, BrollRenderRequest};
use crate::runtime_tools::{resolve_tool, Tool};
use crate::whisper::engine::Segment;

fn app_data(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {e}"))
}

/// Return the current library (with missing-flags refreshed).
#[tauri::command]
pub async fn broll_get_library(app: AppHandle) -> Result<ClipLibrary, String> {
    let dir = app_data(&app)?;
    let mut lib = library::load_library(&dir);
    library::refresh_missing(&mut lib);
    library::save_library(&dir, &lib)?;
    Ok(lib)
}

/// Add a folder, scan its clips, persist, and return the updated library.
#[tauri::command]
pub async fn broll_add_folder(app: AppHandle, folder: String) -> Result<ClipLibrary, String> {
    let dir = app_data(&app)?;
    let ffmpeg = resolve_tool(&app, Tool::Ffmpeg);
    let mut lib = library::load_library(&dir);

    if !lib.folders.contains(&folder) {
        lib.folders.push(folder.clone());
    }
    let new_clips = library::scan_folder(&ffmpeg, &dir, &folder, &lib.clips);
    lib.clips.extend(new_clips);
    library::refresh_missing(&mut lib);
    library::save_library(&dir, &lib)?;
    Ok(lib)
}

/// Set the tags (lowercased) for a clip and persist.
#[tauri::command]
pub async fn broll_set_clip_tags(
    app: AppHandle,
    clip_id: String,
    tags: Vec<String>,
) -> Result<ClipLibrary, String> {
    let dir = app_data(&app)?;
    let mut lib = library::load_library(&dir);
    if let Some(clip) = lib.clips.iter_mut().find(|c| c.id == clip_id) {
        clip.tags = tags
            .into_iter()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
    } else {
        return Err(format!("Clip not found: {clip_id}"));
    }
    library::save_library(&dir, &lib)?;
    Ok(lib)
}

/// Remove a folder and all its clips, persist, and return the updated library.
#[tauri::command]
pub async fn broll_remove_folder(app: AppHandle, folder: String) -> Result<ClipLibrary, String> {
    let dir = app_data(&app)?;
    let mut lib = library::load_library(&dir);
    lib.folders.retain(|f| f != &folder);
    lib.clips.retain(|c| !c.path.starts_with(&folder));
    library::save_library(&dir, &lib)?;
    Ok(lib)
}

/// Suggest up to 5 clips per segment via keyword matching.
#[tauri::command]
pub async fn broll_suggest(
    app: AppHandle,
    segments: Vec<Segment>,
) -> Result<Vec<SegmentSuggestions>, String> {
    let dir = app_data(&app)?;
    let lib = library::load_library(&dir);
    Ok(matching::suggest(&segments, &lib.clips, 5))
}

/// Render the final cutaway MP4. Emits "broll-render-progress" events.
#[tauri::command]
pub async fn broll_render(app: AppHandle, request: BrollRenderRequest) -> Result<String, String> {
    let dir = app_data(&app)?;
    let ffmpeg = resolve_tool(&app, Tool::Ffmpeg);
    let lib = library::load_library(&dir);

    // Probe the main video for dimensions + fps.
    let meta = library::probe_media(&ffmpeg, &request.main_video_path)
        .ok_or("Could not read main video metadata")?;

    // Resolve assignments -> existing, non-missing clip paths.
    let mut clip_paths: Vec<String> = Vec::new();
    let mut filter_assignments: Vec<FilterAssignment> = Vec::new();
    for a in &request.assignments {
        let clip = match lib.clips.iter().find(|c| c.id == a.clip_id) {
            Some(c) if !c.missing && std::path::Path::new(&c.path).exists() => c,
            _ => continue, // skip missing/unknown clips
        };
        let input_index = clip_paths.len() + 1; // 0 is the main video
        clip_paths.push(clip.path.clone());
        filter_assignments.push(FilterAssignment {
            input_index,
            start_s: a.start_ms as f64 / 1000.0,
            end_s: a.end_ms as f64 / 1000.0,
        });
    }

    if filter_assignments.is_empty() {
        return Err("No valid B-roll assignments to render".to_string());
    }

    let filter = build_filter_complex(meta.width, meta.height, &meta.fps, &filter_assignments);
    let video_label = final_video_label(filter_assignments.len());
    let total_ms = meta.duration_ms.max(1);

    let main_video_path = request.main_video_path.clone();
    let output_path = request.output_path.clone();
    let app_for_thread = app.clone();

    let result = tokio::task::spawn_blocking(move || {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};

        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-y").arg("-i").arg(&main_video_path);
        for clip in &clip_paths {
            cmd.arg("-i").arg(clip);
        }
        cmd.arg("-filter_complex").arg(&filter);
        cmd.arg("-map").arg(&video_label);
        cmd.arg("-map").arg("0:a?"); // keep main audio if present
        cmd.arg("-c:v").arg("libx264");
        cmd.arg("-preset").arg("veryfast");
        cmd.arg("-c:a").arg("aac");
        cmd.arg("-movflags").arg("+faststart");
        cmd.arg(&output_path);
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| format!("Failed to start ffmpeg: {e}"))?;
        let stderr = child.stderr.take().ok_or("No ffmpeg stderr")?;
        let reader = BufReader::new(stderr);
        let mut tail = String::new();

        for line in reader.lines().map_while(Result::ok) {
            // ffmpeg progress lines contain "time=00:00:05.00"
            if let Some(idx) = line.find("time=") {
                let t = &line[idx + 5..];
                let token = t.split_whitespace().next().unwrap_or("");
                if let Some(done_ms) = parse_hms_ms(token) {
                    let pct = ((done_ms as f64 / total_ms as f64) * 100.0).clamp(0.0, 99.0) as u32;
                    let _ = app_for_thread.emit("broll-render-progress", pct);
                }
            }
            tail.push_str(&line);
            tail.push('\n');
            if tail.len() > 4000 {
                tail = tail.split_off(tail.len() - 4000);
            }
        }

        let status = child.wait().map_err(|e| format!("Failed to wait for ffmpeg: {e}"))?;
        if !status.success() {
            return Err(format!("ffmpeg failed:\n{}", tail));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Task error: {e}"))?;

    result?;
    let _ = app.emit("broll-render-progress", 100u32);
    Ok(output_path)
}

/// Parse "HH:MM:SS.cc" into milliseconds.
fn parse_hms_ms(token: &str) -> Option<i64> {
    let mut parts = token.split(':');
    let h: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let s_part = parts.next()?;
    let mut sp = s_part.split('.');
    let secs: i64 = sp.next()?.parse().ok()?;
    let frac = sp.next().unwrap_or("0");
    let frac_ms: i64 = format!("{:0<3}", frac).get(..3)?.parse().ok()?;
    Some((h * 3600 + m * 60 + secs) * 1000 + frac_ms)
}
```

- [ ] **Step 2: Register the module in `src-tauri/src/commands/mod.rs`**

Add at the end:

```rust
pub mod broll;
```

- [ ] **Step 3: Register the commands in `src-tauri/src/main.rs`**

Inside `tauri::generate_handler![ ... ]`, add after `commands::alignment::align_segments,`:

```rust
            commands::folders::open_path,
            commands::broll::broll_get_library,
            commands::broll::broll_add_folder,
            commands::broll::broll_set_clip_tags,
            commands::broll::broll_remove_folder,
            commands::broll::broll_suggest,
            commands::broll::broll_render,
```

- [ ] **Step 4: Verify the whole backend compiles**

Run: `cargo build --manifest-path src-tauri/Cargo.toml 2>&1 | tail -15`
Expected: builds with no errors.

- [ ] **Step 5: Run the full backend test suite**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib 2>&1 | tail -15`
Expected: all tests pass (timing + stopwords + matching + render + library).

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/commands/broll.rs src-tauri/src/commands/mod.rs src-tauri/src/main.rs
git commit -m "feat(broll): add Tauri command layer for library, suggest, render"
```

---

## Task 10: Frontend — B-Roll tab markup

**Files:**
- Modify: `src/index.html`

- [ ] **Step 1: Add a B-Roll tab button**

Find the input tab buttons (`#tab-file` / `#tab-youtube`). Immediately after the `#tab-youtube` button element, add:

```html
      <button id="tab-broll" class="tab-btn" type="button">B-Roll</button>
```

- [ ] **Step 2: Add the B-Roll section**

After the closing `</section>` of the export section (search for `id="export-section"` and find its end), add a new top-level section inside `<main id="app">`:

```html
    <!-- B-Roll Mode -->
    <section id="broll-section" class="card hidden">
      <h2 class="section-title">🎞️ B-Roll</h2>
      <p class="section-note">Tag klip lokal, lalu tempel B-roll per segmen (cutaway, audio asli tetap).</p>

      <!-- Library panel -->
      <div class="broll-library">
        <div class="broll-library-header">
          <h3>Library Klip</h3>
          <div class="broll-library-actions">
            <button id="btn-broll-add-folder" class="btn btn-secondary" type="button">+ Tambah Folder</button>
            <button id="btn-broll-refresh" class="btn btn-ghost" type="button">Refresh</button>
          </div>
        </div>
        <div id="broll-clips" class="broll-clips"></div>
      </div>

      <!-- Main video selection -->
      <div class="broll-main-video">
        <h3>Video Utama</h3>
        <button id="btn-broll-pick-main" class="btn btn-secondary" type="button">Pilih Video Utama</button>
        <span id="broll-main-name" class="broll-main-name"></span>
      </div>

      <!-- Segment assignment list -->
      <div id="broll-segments" class="broll-segments"></div>

      <!-- Render -->
      <div class="broll-render-row">
        <button id="btn-broll-render" class="btn btn-primary" type="button" disabled>Render MP4</button>
        <div id="broll-render-progress" class="broll-render-progress hidden">
          <div id="broll-render-fill" class="broll-render-fill" style="width:0%"></div>
        </div>
        <span id="broll-render-status" class="broll-render-status"></span>
      </div>
    </section>
```

- [ ] **Step 3: Verify the app still loads**

Run: `cargo build --manifest-path src-tauri/Cargo.toml 2>&1 | tail -3`
Expected: builds (HTML is bundled as `frontendDist`, no compile step).

- [ ] **Step 4: Commit**

```bash
git add src/index.html
git commit -m "feat(broll): add B-Roll tab markup"
```

---

## Task 11: Frontend — B-Roll styles

**Files:**
- Modify: `src/styles/index.css`

- [ ] **Step 1: Append styles to `src/styles/index.css`**

```css
/* ===== B-Roll ===== */
.broll-library,
.broll-main-video { margin-bottom: 20px; }
.broll-library-header {
  display: flex; align-items: center; justify-content: space-between; margin-bottom: 10px;
}
.broll-library-actions { display: flex; gap: 8px; }
.broll-clips {
  display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 12px;
}
.broll-clip {
  border: 1px solid var(--border, #2a2a2a); border-radius: 8px; padding: 8px; background: rgba(255,255,255,0.02);
}
.broll-clip.missing { opacity: 0.4; }
.broll-clip img { width: 100%; height: 90px; object-fit: cover; border-radius: 6px; background: #111; }
.broll-clip-name { font-size: 12px; margin: 6px 0 4px; word-break: break-all; }
.broll-clip-tags { width: 100%; font-size: 12px; padding: 4px 6px; border-radius: 6px;
  border: 1px solid var(--border, #2a2a2a); background: rgba(0,0,0,0.3); color: inherit; }
.broll-main-name { margin-left: 10px; font-size: 13px; opacity: 0.8; }
.broll-segments { display: flex; flex-direction: column; gap: 10px; margin: 16px 0; }
.broll-seg-row {
  display: grid; grid-template-columns: 1fr 120px; gap: 12px; align-items: center;
  border: 1px solid var(--border, #2a2a2a); border-radius: 8px; padding: 10px;
}
.broll-seg-text { font-size: 13px; }
.broll-seg-time { font-size: 11px; opacity: 0.6; margin-bottom: 4px; }
.broll-seg-suggestions { display: flex; gap: 6px; margin-top: 8px; flex-wrap: wrap; }
.broll-seg-suggestions img {
  width: 64px; height: 36px; object-fit: cover; border-radius: 4px; cursor: pointer;
  border: 2px solid transparent;
}
.broll-seg-suggestions img.assigned { border-color: var(--accent, #6c8cff); }
.broll-seg-assigned { text-align: center; }
.broll-seg-assigned img { width: 100%; height: 60px; object-fit: cover; border-radius: 6px; }
.broll-seg-clear { font-size: 11px; cursor: pointer; opacity: 0.7; }
.broll-render-row { display: flex; align-items: center; gap: 12px; margin-top: 16px; }
.broll-render-progress { flex: 1; height: 8px; background: rgba(255,255,255,0.1); border-radius: 4px; overflow: hidden; }
.broll-render-fill { height: 100%; width: 0%; background: var(--accent, #6c8cff); transition: width 0.2s; }
.broll-render-status { font-size: 12px; opacity: 0.8; }
```

- [ ] **Step 2: Commit**

```bash
git add src/styles/index.css
git commit -m "feat(broll): add B-Roll styles"
```

---

## Task 12: Frontend — B-Roll logic

**Files:**
- Modify: `src/scripts/app.js`

- [ ] **Step 1: Extend state**

In the `state` object, add these fields (after `enableAlignment: false,`):

```js
  brollLibrary: { folders: [], clips: [] },
  brollMainVideo: null,
  brollAssignments: {},   // { [segmentIndex]: clipId }
  brollSuggestions: {},   // { [segmentIndex]: [clipId, ...] }
```

- [ ] **Step 2: Add DOM refs**

In `initDom()`'s `dom = { ... }`, add:

```js
    tabBroll: $('#tab-broll'),
    brollSection: $('#broll-section'),
    brollClips: $('#broll-clips'),
    brollSegments: $('#broll-segments'),
    btnBrollAddFolder: $('#btn-broll-add-folder'),
    btnBrollRefresh: $('#btn-broll-refresh'),
    btnBrollPickMain: $('#btn-broll-pick-main'),
    brollMainName: $('#broll-main-name'),
    btnBrollRender: $('#btn-broll-render'),
    brollRenderProgress: $('#broll-render-progress'),
    brollRenderFill: $('#broll-render-fill'),
    brollRenderStatus: $('#broll-render-status'),
```

- [ ] **Step 3: Add B-Roll functions**

Add these functions near the other top-level functions (e.g. after `handleExport`):

```js
// ===== B-Roll =====
function clipById(id) {
  return state.brollLibrary.clips.find((c) => c.id === id) || null;
}

async function loadBrollLibrary() {
  try {
    state.brollLibrary = await invoke('broll_get_library');
    renderBrollClips();
    renderBrollSegments();
  } catch (err) {
    console.error('Failed to load B-roll library:', err);
  }
}

function renderBrollClips() {
  const clips = state.brollLibrary.clips;
  if (!clips.length) {
    dom.brollClips.innerHTML = '<p class="section-note">Belum ada klip. Tambah folder berisi video.</p>';
    return;
  }
  dom.brollClips.innerHTML = clips
    .map((c) => `
      <div class="broll-clip ${c.missing ? 'missing' : ''}">
        ${c.thumbnail_data_uri ? `<img src="${c.thumbnail_data_uri}" alt="">` : '<div style="height:90px"></div>'}
        <div class="broll-clip-name">${escapeHtml(c.file_name)}</div>
        <input class="broll-clip-tags" data-clip-id="${c.id}" placeholder="tag, dipisah koma"
          value="${escapeHtml(c.tags.join(', '))}">
      </div>`)
    .join('');
  dom.brollClips.querySelectorAll('.broll-clip-tags').forEach((input) => {
    input.addEventListener('change', async (e) => {
      const id = e.target.dataset.clipId;
      const tags = e.target.value.split(',').map((t) => t.trim()).filter(Boolean);
      try {
        state.brollLibrary = await invoke('broll_set_clip_tags', { clipId: id, tags });
        await refreshBrollSuggestions();
      } catch (err) {
        console.error('Failed to set tags:', err);
      }
    });
  });
}

async function refreshBrollSuggestions() {
  if (!state.segments.length) return;
  try {
    const list = await invoke('broll_suggest', { segments: state.segments });
    state.brollSuggestions = {};
    for (const s of list) state.brollSuggestions[s.segment_index] = s.clip_ids;
    renderBrollSegments();
  } catch (err) {
    console.error('Failed to get suggestions:', err);
  }
}

function renderBrollSegments() {
  if (!state.segments.length) {
    dom.brollSegments.innerHTML = '<p class="section-note">Transkrip dulu di tab File/YouTube, lalu kembali ke sini.</p>';
    return;
  }
  dom.brollSegments.innerHTML = state.segments
    .map((seg) => {
      const suggestions = state.brollSuggestions[seg.index] || [];
      const assignedId = state.brollAssignments[seg.index];
      const assigned = assignedId ? clipById(assignedId) : null;
      const sugHtml = suggestions
        .map((id) => {
          const c = clipById(id);
          if (!c) return '';
          return `<img src="${c.thumbnail_data_uri}" title="${escapeHtml(c.file_name)}"
            class="${id === assignedId ? 'assigned' : ''}" data-seg="${seg.index}" data-clip="${id}">`;
        })
        .join('');
      const assignedHtml = assigned
        ? `<div class="broll-seg-assigned">
             <img src="${assigned.thumbnail_data_uri}" alt="">
             <div class="broll-seg-clear" data-seg="${seg.index}">✕ hapus</div>
           </div>`
        : '<div class="broll-seg-assigned"><span class="section-note">—</span></div>';
      return `
        <div class="broll-seg-row">
          <div>
            <div class="broll-seg-time">${formatTimestamp(seg.start_ms)} → ${formatTimestamp(seg.end_ms)}</div>
            <div class="broll-seg-text">${escapeHtml(seg.text)}</div>
            <div class="broll-seg-suggestions">${sugHtml || '<span class="section-note">tidak ada saran</span>'}</div>
          </div>
          ${assignedHtml}
        </div>`;
    })
    .join('');

  dom.brollSegments.querySelectorAll('.broll-seg-suggestions img').forEach((img) => {
    img.addEventListener('click', (e) => {
      const segIdx = Number(e.target.dataset.seg);
      const clipId = e.target.dataset.clip;
      state.brollAssignments[segIdx] = clipId;
      renderBrollSegments();
      updateBrollRenderButton();
    });
  });
  dom.brollSegments.querySelectorAll('.broll-seg-clear').forEach((el) => {
    el.addEventListener('click', (e) => {
      delete state.brollAssignments[Number(e.target.dataset.seg)];
      renderBrollSegments();
      updateBrollRenderButton();
    });
  });
}

function updateBrollRenderButton() {
  const hasAssignments = Object.keys(state.brollAssignments).length > 0;
  dom.btnBrollRender.disabled = !(state.brollMainVideo && hasAssignments);
}

async function handleBrollAddFolder() {
  try {
    const folder = await open({ directory: true, multiple: false });
    if (!folder) return;
    const path = typeof folder === 'string' ? folder : folder.path || folder;
    dom.brollClips.innerHTML = '<p class="section-note">Memindai folder...</p>';
    state.brollLibrary = await invoke('broll_add_folder', { folder: path });
    renderBrollClips();
    await refreshBrollSuggestions();
  } catch (err) {
    console.error('Add folder failed:', err);
  }
}

async function handleBrollPickMain() {
  try {
    const selected = await open({
      multiple: false,
      filters: [{ name: 'Video', extensions: ['mp4', 'mov', 'mkv', 'webm', 'm4v', 'avi'] }],
    });
    if (!selected) return;
    state.brollMainVideo = typeof selected === 'string' ? selected : selected.path || selected;
    dom.brollMainName.textContent = String(state.brollMainVideo).split(/[/\\]/).pop();
    updateBrollRenderButton();
  } catch (err) {
    console.error('Pick main video failed:', err);
  }
}

async function handleBrollRender() {
  if (dom.btnBrollRender.disabled) return;
  const outPath = await save({
    defaultPath: 'broll-output.mp4',
    filters: [{ name: 'MP4', extensions: ['mp4'] }],
  });
  if (!outPath) return;

  const assignments = Object.entries(state.brollAssignments).map(([segIdx, clipId]) => {
    const seg = state.segments.find((s) => s.index === Number(segIdx));
    return { start_ms: seg.start_ms, end_ms: seg.end_ms, clip_id: clipId };
  });

  dom.btnBrollRender.disabled = true;
  dom.brollRenderProgress.classList.remove('hidden');
  dom.brollRenderFill.style.width = '0%';
  dom.brollRenderStatus.textContent = 'Rendering...';

  try {
    const result = await invoke('broll_render', {
      request: { main_video_path: state.brollMainVideo, output_path: outPath, assignments },
    });
    dom.brollRenderStatus.textContent = 'Selesai!';
    await invoke('open_path', { path: result });
  } catch (err) {
    dom.brollRenderStatus.textContent = `Error: ${err}`;
    console.error('Render failed:', err);
  } finally {
    dom.btnBrollRender.disabled = false;
    updateBrollRenderButton();
  }
}
```

- [ ] **Step 4: Wire `switchTab` to show the B-Roll section**

In `switchTab(tab)`, make sure the B-Roll section toggles. Find where sections are shown/hidden and add handling. If `switchTab` only manages input tabs, instead add an explicit click handler in Step 5 that hides other top-level sections and shows `#broll-section`. Add this helper:

```js
function showBrollMode() {
  dom.brollSection.classList.remove('hidden');
  loadBrollLibrary();
  refreshBrollSuggestions();
}
```

- [ ] **Step 5: Add event listeners**

In `setupEventListeners()`, add:

```js
  dom.tabBroll?.addEventListener('click', showBrollMode);
  dom.btnBrollAddFolder?.addEventListener('click', handleBrollAddFolder);
  dom.btnBrollRefresh?.addEventListener('click', loadBrollLibrary);
  dom.btnBrollPickMain?.addEventListener('click', handleBrollPickMain);
  dom.btnBrollRender?.addEventListener('click', handleBrollRender);
```

- [ ] **Step 6: Add the render progress listener**

In `setupTauriListeners()`, add:

```js
  listen('broll-render-progress', (event) => {
    const pct = Number(event.payload) || 0;
    dom.brollRenderFill.style.width = `${pct}%`;
  });
```

- [ ] **Step 7: Commit**

```bash
git add src/scripts/app.js
git commit -m "feat(broll): add frontend library, suggestions, assign, render"
```

---

## Task 13: End-to-end manual verification

**Files:** none (manual).

- [ ] **Step 1: Build & run the app**

Run: `cargo run --manifest-path src-tauri/Cargo.toml 2>&1 | tail -20`
(or your usual dev command, e.g. `cargo tauri dev` if configured).
Expected: app window opens.

- [ ] **Step 2: Verify the flow**

1. In the File tab, transcribe a short video so `state.segments` is populated.
2. Click the **B-Roll** tab.
3. **+ Tambah Folder** → pick a folder with 2–3 short clips → thumbnails appear.
4. Add tags to a clip that match words in your transcript → suggestions appear under matching segments.
5. Click a suggestion thumbnail → it shows as assigned (highlighted).
6. **Pilih Video Utama** → pick the main video.
7. **Render MP4** → choose an output path → progress bar advances → on success the output is revealed in the file manager.
8. Open the MP4: confirm the assigned clip appears as a cutaway during its segment and the original audio continues.

- [ ] **Step 3: Confirm the backend test suite is green**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib 2>&1 | tail -10`
Expected: all tests pass.

- [ ] **Step 4: Commit any fixes found during verification**

```bash
git add -A
git commit -m "fix(broll): address issues found during manual verification"
```

---

## Notes for the implementer

- **Indonesian content:** keyword matching is intentionally loose (substring both ways) so loan/tech words still match. If suggestions are too noisy, tighten `score` to exact-token matches in `matching.rs`.
- **Clip shorter than its segment:** v1 does not loop — the clip plays once and the main video shows for the remainder. This is expected.
- **No live preview:** v1 preview is per-segment thumbnails only; the rendered MP4 is the source of truth. A live `<video>` preview is a documented post-v1 item.
- **All pure logic is unit-tested** (stopwords, matching, filter builder, metadata parser). ffmpeg/filesystem/UI paths are verified manually in Task 13.
