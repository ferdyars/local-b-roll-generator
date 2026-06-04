use serde::{Deserialize, Serialize};

use super::engine::Segment;

/// A single structural timing problem found in a list of segments.
///
/// These are *structural* invariants only. They catch overlapping, out-of-order,
/// zero/negative-duration, negative, and out-of-bounds timestamps. They do NOT
/// detect a constant global offset (subtitles uniformly early/late) — a shifted
/// track still satisfies every invariant here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimingIssue {
    /// `start_ms` is below zero.
    NegativeStart { index: usize, start_ms: i64 },
    /// `end_ms <= start_ms` (zero or negative duration).
    NonPositiveDuration {
        index: usize,
        start_ms: i64,
        end_ms: i64,
    },
    /// This segment starts before the previous segment started.
    OutOfOrder {
        index: usize,
        prev_start_ms: i64,
        start_ms: i64,
    },
    /// This segment starts before the previous segment ended.
    Overlap {
        index: usize,
        prev_end_ms: i64,
        start_ms: i64,
    },
    /// This segment ends after the audio finishes.
    ExceedsAudio {
        index: usize,
        end_ms: i64,
        audio_duration_ms: i64,
    },
}

/// Result of analyzing a list of segments for structural timing problems.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimingReport {
    pub issues: Vec<TimingIssue>,
}

impl TimingReport {
    /// True when no structural timing problems were found.
    pub fn is_aligned(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Analyze segments for structural timing invariants.
///
/// `audio_duration_ms` is optional: pass `Some(dur)` to also flag segments that
/// run past the end of the audio; pass `None` to skip that check.
///
/// Touching segments (`prev.end_ms == seg.start_ms`) are allowed and are NOT an
/// overlap.
pub fn analyze_timing(segments: &[Segment], audio_duration_ms: Option<i64>) -> TimingReport {
    let mut issues = Vec::new();
    let mut prev: Option<&Segment> = None;

    for seg in segments {
        if seg.start_ms < 0 {
            issues.push(TimingIssue::NegativeStart {
                index: seg.index,
                start_ms: seg.start_ms,
            });
        }

        if seg.end_ms <= seg.start_ms {
            issues.push(TimingIssue::NonPositiveDuration {
                index: seg.index,
                start_ms: seg.start_ms,
                end_ms: seg.end_ms,
            });
        }

        if let Some(p) = prev {
            if seg.start_ms < p.start_ms {
                issues.push(TimingIssue::OutOfOrder {
                    index: seg.index,
                    prev_start_ms: p.start_ms,
                    start_ms: seg.start_ms,
                });
            }
            if seg.start_ms < p.end_ms {
                issues.push(TimingIssue::Overlap {
                    index: seg.index,
                    prev_end_ms: p.end_ms,
                    start_ms: seg.start_ms,
                });
            }
        }

        if let Some(dur) = audio_duration_ms {
            if seg.end_ms > dur {
                issues.push(TimingIssue::ExceedsAudio {
                    index: seg.index,
                    end_ms: seg.end_ms,
                    audio_duration_ms: dur,
                });
            }
        }

        prev = Some(seg);
    }

    TimingReport { issues }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a segment quickly for tests.
    fn seg(index: usize, start_ms: i64, end_ms: i64) -> Segment {
        Segment {
            index,
            start_ms,
            end_ms,
            text: format!("segment {index}"),
        }
    }

    #[test]
    fn empty_input_is_aligned() {
        let report = analyze_timing(&[], Some(10_000));
        assert!(report.is_aligned());
        assert!(report.issues.is_empty());
    }

    #[test]
    fn well_formed_segments_have_no_issues() {
        let segments = vec![seg(1, 0, 2000), seg(2, 2000, 4000), seg(3, 4500, 6000)];
        let report = analyze_timing(&segments, Some(6000));
        assert!(report.is_aligned(), "unexpected issues: {:?}", report.issues);
    }

    #[test]
    fn touching_segments_are_not_overlap() {
        // prev.end_ms == seg.start_ms is allowed.
        let segments = vec![seg(1, 0, 2000), seg(2, 2000, 4000)];
        let report = analyze_timing(&segments, None);
        assert!(report.is_aligned(), "unexpected issues: {:?}", report.issues);
    }

    #[test]
    fn overlapping_segments_are_flagged() {
        let segments = vec![seg(1, 0, 2500), seg(2, 2000, 4000)];
        let report = analyze_timing(&segments, None);
        assert!(report.issues.contains(&TimingIssue::Overlap {
            index: 2,
            prev_end_ms: 2500,
            start_ms: 2000,
        }));
    }

    #[test]
    fn out_of_order_segments_are_flagged() {
        let segments = vec![seg(1, 3000, 4000), seg(2, 1000, 2000)];
        let report = analyze_timing(&segments, None);
        assert!(report.issues.contains(&TimingIssue::OutOfOrder {
            index: 2,
            prev_start_ms: 3000,
            start_ms: 1000,
        }));
    }

    #[test]
    fn zero_duration_segment_is_flagged() {
        let segments = vec![seg(1, 1000, 1000)];
        let report = analyze_timing(&segments, None);
        assert!(report.issues.contains(&TimingIssue::NonPositiveDuration {
            index: 1,
            start_ms: 1000,
            end_ms: 1000,
        }));
    }

    #[test]
    fn negative_duration_segment_is_flagged() {
        let segments = vec![seg(1, 2000, 1000)];
        let report = analyze_timing(&segments, None);
        assert!(report.issues.contains(&TimingIssue::NonPositiveDuration {
            index: 1,
            start_ms: 2000,
            end_ms: 1000,
        }));
    }

    #[test]
    fn negative_start_is_flagged() {
        let segments = vec![seg(1, -100, 500)];
        let report = analyze_timing(&segments, None);
        assert!(report.issues.contains(&TimingIssue::NegativeStart {
            index: 1,
            start_ms: -100,
        }));
    }

    #[test]
    fn segment_past_audio_end_is_flagged() {
        let segments = vec![seg(1, 0, 2000), seg(2, 2000, 12_000)];
        let report = analyze_timing(&segments, Some(10_000));
        assert!(report.issues.contains(&TimingIssue::ExceedsAudio {
            index: 2,
            end_ms: 12_000,
            audio_duration_ms: 10_000,
        }));
    }

    #[test]
    fn audio_duration_check_skipped_when_none() {
        // Same segment, but with no duration provided -> no ExceedsAudio issue.
        let segments = vec![seg(1, 0, 12_000)];
        let report = analyze_timing(&segments, None);
        assert!(report.is_aligned(), "unexpected issues: {:?}", report.issues);
    }

    #[test]
    fn a_global_offset_is_not_detected_by_structural_checks() {
        // Documents the known limitation: shifting every timestamp by a
        // constant keeps all structural invariants satisfied.
        let base = vec![seg(1, 0, 2000), seg(2, 2000, 4000)];
        let offset = 5000;
        let shifted: Vec<Segment> = base
            .iter()
            .map(|s| seg(s.index, s.start_ms + offset, s.end_ms + offset))
            .collect();
        let report = analyze_timing(&shifted, None);
        assert!(
            report.is_aligned(),
            "structural checks unexpectedly caught a global offset: {:?}",
            report.issues
        );
    }
}
