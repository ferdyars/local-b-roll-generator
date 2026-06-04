use super::Segment;

/// Format milliseconds to VTT timestamp: HH:MM:SS.mmm
fn format_timestamp(ms: i64) -> String {
    let hours = ms / 3_600_000;
    let minutes = (ms % 3_600_000) / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{:02}:{:02}:{:02}.{:03}", hours, minutes, seconds, millis)
}

/// Generate WebVTT formatted subtitle string
pub fn generate(segments: &[Segment]) -> String {
    let mut output = String::from("WEBVTT\n\n");

    for seg in segments.iter() {
        output.push_str(&format!(
            "{} --> {}\n",
            format_timestamp(seg.start_ms),
            format_timestamp(seg.end_ms)
        ));
        output.push_str(&format!("{}\n\n", seg.text));
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_timestamp() {
        assert_eq!(format_timestamp(1500), "00:00:01.500");
    }

    #[test]
    fn test_generate_vtt() {
        let segments = vec![Segment {
            index: 1,
            start_ms: 0,
            end_ms: 2000,
            text: "Hello".to_string(),
        }];
        let result = generate(&segments);
        assert!(result.starts_with("WEBVTT"));
        assert!(result.contains("00:00:00.000 --> 00:00:02.000"));
    }
}
