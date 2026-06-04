use super::Segment;

/// Generate plain text transcript (no timestamps)
pub fn generate(segments: &[Segment]) -> String {
    segments
        .iter()
        .map(|s| s.text.clone())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Generate plain text transcript with timestamps
pub fn generate_with_timestamps(segments: &[Segment]) -> String {
    let mut output = String::new();

    for seg in segments.iter() {
        let start_secs = seg.start_ms as f64 / 1000.0;
        let end_secs = seg.end_ms as f64 / 1000.0;
        output.push_str(&format!(
            "[{:.1}s - {:.1}s] {}\n",
            start_secs, end_secs, seg.text
        ));
    }

    output
}
