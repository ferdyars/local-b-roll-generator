// Regression test for the AAC priming timing offset.
//
// A click placed at exactly 1.000s, encoded to AAC (which adds encoder priming
// delay), must still decode to ~1.000s. The previous symphonia-based decoder
// left the click at ~1.06-1.13s (a constant "subtitles late" offset); decoding
// via ffmpeg corrects it.
//
// This test needs a system `ffmpeg` to build the fixture. If none is found it
// skips (so CI without ffmpeg stays green).

use std::path::PathBuf;
use std::process::Command;

use local_subtitle_generator::audio::decoder::decode_audio_to_pcm;

fn find_ffmpeg() -> Option<PathBuf> {
    for cand in [
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        "/usr/bin/ffmpeg",
    ] {
        if std::path::Path::new(cand).exists() {
            return Some(PathBuf::from(cand));
        }
    }
    let out = Command::new("which").arg("ffmpeg").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let path = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim().to_string());
    path.exists().then_some(path)
}

#[test]
fn aac_priming_offset_is_corrected() {
    let Some(ffmpeg) = find_ffmpeg() else {
        eprintln!("skipping aac_priming_offset_is_corrected: no ffmpeg found");
        return;
    };

    let dir = std::env::temp_dir();
    let wav = dir.join("lsg_decode_click.wav");
    let m4a = dir.join("lsg_decode_click.m4a");

    // Write 3s of silence, 16kHz mono, with a 20ms 1kHz tone burst at t=1.000s.
    let sr: usize = 16000;
    let click_at = sr; // sample index for 1.000s
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: sr as u32,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    {
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        for i in 0..(3 * sr) {
            let v: i16 = if i >= click_at && i < click_at + sr / 50 {
                let t = (i - click_at) as f32 / sr as f32;
                (30000.0 * (2.0 * std::f32::consts::PI * 1000.0 * t).sin()) as i16
            } else {
                0
            };
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
    }

    // Encode to AAC/.m4a (introduces encoder priming delay).
    let status = Command::new(&ffmpeg)
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(&wav)
        .args(["-c:a", "aac"])
        .arg(&m4a)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg failed to encode fixture");

    // Decode through the real app path.
    let samples = decode_audio_to_pcm(m4a.to_str().unwrap(), &ffmpeg).expect("decode failed");

    // Find the click (first sample clearly above the noise floor).
    let idx = samples
        .iter()
        .position(|s| s.abs() > 0.05)
        .expect("click not found in decoded audio");
    let t = idx as f64 / sr as f64;

    assert!(
        (t - 1.0).abs() < 0.03,
        "click decoded at {t:.4}s, expected ~1.000s (timing offset regression)"
    );
}
