/// Simple in-place audio preprocessing:
/// - High-pass filter (~80 Hz) to remove rumble
/// - Low-pass filter (~8000 Hz) to reduce hiss
/// - Light normalization to keep levels consistent
pub fn preprocess(samples: &mut [f32], sample_rate: f32) {
    if samples.is_empty() {
        return;
    }

    let hp_cut = 80.0_f32;
    let lp_cut = 8000.0_f32.min(sample_rate * 0.45);

    // One-pole high-pass
    let hp_rc = 1.0 / (2.0 * std::f32::consts::PI * hp_cut);
    let dt = 1.0 / sample_rate;
    let hp_alpha = hp_rc / (hp_rc + dt);

    let mut hp_prev_x = samples[0];
    let mut hp_prev_y = 0.0_f32;
    for x in samples.iter_mut() {
        let y = hp_alpha * (hp_prev_y + *x - hp_prev_x);
        hp_prev_x = *x;
        hp_prev_y = y;
        *x = y;
    }

    // One-pole low-pass
    let lp_rc = 1.0 / (2.0 * std::f32::consts::PI * lp_cut);
    let lp_alpha = dt / (lp_rc + dt);

    let mut lp_prev_y = samples[0];
    for x in samples.iter_mut() {
        let y = lp_prev_y + lp_alpha * (*x - lp_prev_y);
        lp_prev_y = y;
        *x = y;
    }

    // Light normalization to target RMS ~ -16 dBFS
    let rms = {
        let mut acc = 0.0_f32;
        let mut n = 0usize;
        for &s in samples.iter() {
            acc += s * s;
            n += 1;
        }
        if n == 0 {
            0.0
        } else {
            (acc / n as f32).sqrt()
        }
    };

    if rms > 0.0001 {
        // target_rms ≈ 0.16 (sekitar -16 dBFS)
        let target_rms = 0.16_f32;
        let gain = (target_rms / rms).clamp(0.25, 4.0); // batasi gain ekstrem
        for s in samples.iter_mut() {
            *s = (*s * gain).clamp(-1.0, 1.0);
        }
    }
}

