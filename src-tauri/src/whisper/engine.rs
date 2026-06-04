use serde::{Deserialize, Serialize};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// A single subtitle segment with timing and text
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    pub index: usize,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// Transcription mode
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TranscriptionMode {
    Word,
    Sentence,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeRule {
    pub start_ms: i64,
    pub end_ms: i64,
    pub mode_str: String, // "word" or "sentence"
}

/// Transcribe audio samples using whisper.cpp via whisper-rs
pub fn transcribe(
    model_path: &str,
    samples: &[f32],
    language: &str,
    mode: &TranscriptionMode,
    custom_rules: Option<Vec<TimeRule>>,
) -> Result<Vec<Segment>, String> {
    let mut ctx_params = WhisperContextParameters::default();
    ctx_params.use_gpu = true; // explicitly request Metal GPU

    let ctx = WhisperContext::new_with_params(model_path, ctx_params)
        .map_err(|e| format!("Failed to load whisper model: {}", e))?;

    let mut state = ctx
        .create_state()
        .map_err(|e| format!("Failed to create whisper state: {}", e))?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });

    // Make decoding as deterministic as possible to reduce hallucinations.
    // Temperature 0.0 + greedy sampling = minimal randomness.
    params.set_temperature(0.0);
    params.set_temperature_inc(0.0);

    // Set language
    if language == "auto" {
        params.set_language(Some("auto"));
    } else {
        params.set_language(Some(language));
    }

    // Always enable token timestamps so we can extract word-level timings if needed
    params.set_token_timestamps(true);

    if *mode == TranscriptionMode::Word {
        // Strict global word level
        params.set_max_len(1);
        params.set_split_on_word(true);
    } else {
        // For Sentence or Custom, we use default segmentation
        params.set_max_len(0);
    }

    // General settings
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_translate(false);
    params.set_no_timestamps(false);

    // Limit CPU threads to ~80% to prevent OS lag
    let max_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4); // fallback to 4 if detection fails
        
    let safe_threads = std::cmp::max(1, (max_threads as f32 * 0.8).round() as i32);
    params.set_n_threads(safe_threads);

    // Run the transcription
    state
        .full(params, samples)
        .map_err(|e| format!("Transcription failed: {}", e))?;

    // Extract segments
    let n_segments = state.full_n_segments().map_err(|e| format!("{}", e))?;
    let mut segments = Vec::new();
    let rules = custom_rules.unwrap_or_default();

    for i in 0..n_segments {
        let text = state
            .full_get_segment_text(i)
            .map_err(|e| format!("Failed to get segment text: {}", e))?;

        let start = state
            .full_get_segment_t0(i)
            .map_err(|e| format!("Failed to get segment start: {}", e))?;

        let end = state
            .full_get_segment_t1(i)
            .map_err(|e| format!("Failed to get segment end: {}", e))?;

        let start_ms = start as i64 * 10;
        let end_ms = end as i64 * 10;

        // Determine effective mode for this segment
        let mut effective_mode = if *mode == TranscriptionMode::Word {
            TranscriptionMode::Word
        } else {
            TranscriptionMode::Sentence
        };

        if *mode == TranscriptionMode::Custom {
            // Find the last rule that overlaps this segment's center time
            let center_ms = (start_ms + end_ms) / 2;
            for rule in &rules {
                if center_ms >= rule.start_ms && center_ms <= rule.end_ms {
                    if rule.mode_str == "word" {
                        effective_mode = TranscriptionMode::Word;
                    } else {
                        effective_mode = TranscriptionMode::Sentence;
                    }
                }
            }
        }

        if effective_mode == TranscriptionMode::Word {
            // Extract tokens manually for word level grouping
            let n_tokens = state.full_n_tokens(i).unwrap_or(0);
            for t in 0..n_tokens {
                if let Ok(token_data) = state.full_get_token_data(i, t) {
                    let token_text = state.full_get_token_text(i, t).unwrap_or_default();
                    
                    let t_start_ms = token_data.t0 as i64 * 10;
                    let t_end_ms = token_data.t1 as i64 * 10;
                    let trimmed = token_text.trim().to_string();
                    
                    // Exclude empty tokens or tokens without timestamps (like special tokens)
                    if !trimmed.is_empty() && (token_data.t0 > 0 || token_data.t1 > 0 || t_end_ms > 0) {
                        segments.push(Segment {
                            index: segments.len() + 1,
                            start_ms: t_start_ms,
                            end_ms: t_end_ms,
                            text: trimmed,
                        });
                    }
                }
            }
        } else {
            // Normal sentence extraction
            let trimmed = text.trim().to_string();
            if !trimmed.is_empty() {
                segments.push(Segment {
                    index: segments.len() + 1,
                    start_ms,
                    end_ms,
                    text: trimmed,
                });
            }
        }
    }

    Ok(segments)
}
