use super::Segment;

/// Format milliseconds to SRT timestamp: HH:MM:SS,mmm
fn format_timestamp(ms: i64) -> String {
    let hours = ms / 3_600_000;
    let minutes = (ms % 3_600_000) / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{:02}:{:02}:{:02},{:03}", hours, minutes, seconds, millis)
}

/// Generate SRT formatted subtitle string
pub fn generate(segments: &[Segment]) -> String {
    let mut output = String::new();

    for (i, seg) in segments.iter().enumerate() {
        output.push_str(&format!("{}\n", i + 1));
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
        assert_eq!(format_timestamp(0), "00:00:00,000");
        assert_eq!(format_timestamp(1500), "00:00:01,500");
        assert_eq!(format_timestamp(65000), "00:01:05,000");
        assert_eq!(format_timestamp(3661500), "01:01:01,500");
    }

    #[test]
    fn test_generate_srt() {
        let segments = vec![
            Segment {
                index: 1,
                start_ms: 0,
                end_ms: 2000,
                text: "Hello world".to_string(),
            },
            Segment {
                index: 2,
                start_ms: 2500,
                end_ms: 5000,
                text: "This is a test".to_string(),
            },
        ];

        let result = generate(&segments);
        assert!(result.contains("1\n00:00:00,000 --> 00:00:02,000\nHello world"));
        assert!(result.contains("2\n00:00:02,500 --> 00:00:05,000\nThis is a test"));
    }
}
