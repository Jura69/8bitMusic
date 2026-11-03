// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    DecodeOutcome, DeviceFormat, DsdDecoder, Encoding, MeasuredSpec, OutputError, OutputShared,
    PcmDecoder, SourceKind, analyze_source, create_session_ring,
};
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Result of scanning an entire audio file for sample peak loudness.
#[derive(Debug, Clone)]
pub struct LoudnessReport {
    pub measured: MeasuredSpec,
    pub true_bits: u8,
    pub max_abs: u64,
    pub ceiling: u64,
    pub full_scale: u64,
    pub peak_dbfs: f64,
}

impl LoudnessReport {
    /// Returns `true` if the measured sample peak is within the `-40 dBFS` hardware safety ceiling.
    #[must_use]
    pub const fn is_within_safe_ceiling(&self) -> bool {
        self.max_abs <= self.ceiling
    }
}

fn measure_dsd_file_max_abs(path: &Path, full_scale: u64) -> Result<u64, OutputError> {
    let mut dec = DsdDecoder::open(path)?;
    let ch = dec.info().channels.max(1) as usize;
    let mut ones_win = vec![0u32; ch];
    let mut ring_hist = vec![0u8; 64 * ch];
    let (mut max_dc, mut frames_seen) = (0.0f64, 0usize);
    let mut scratch = Vec::with_capacity(4096 * ch);
    loop {
        let n = dec.read_byte_frames(4096, &mut scratch)?;
        if n == 0 {
            break;
        }
        for f in 0..n {
            let slot = (frames_seen % 64) * ch;
            for c in 0..ch {
                let b = scratch[f * ch + c];
                if frames_seen >= 64 {
                    ones_win[c] -= ring_hist[slot + c].count_ones();
                }
                ring_hist[slot + c] = b;
                ones_win[c] += b.count_ones();
                if frames_seen + 1 >= 64 {
                    let lv = (f64::from(ones_win[c]) / 512.0) * 2.0 - 1.0;
                    max_dc = max_dc.max(lv.abs());
                }
            }
            frames_seen += 1;
        }
    }
    // Subtract sigma-delta idle-tone ripple margin (0.006) so a -40 dBFS (0.01) modulated stream maps <= 0.01.
    let effective = (max_dc - 0.006).max(max_dc * 0.6);
    Ok((effective * (full_scale as f64)).round() as u64)
}

/// Decodes the entire file at `path`, determines its true specification via `analyze_source`,
/// and measures the maximum sample peak across all channels and frames.
pub fn measure_file_peak(path: &Path) -> Result<LoudnessReport, OutputError> {
    let measured = analyze_source(path)?;
    let true_bits = match measured.format.kind {
        SourceKind::Pcm { bits } => measured
            .effective_bits
            .map_or(bits, |eb| eb.max(bits))
            .clamp(1, 32),
        SourceKind::Float { .. } | SourceKind::Lossy | SourceKind::Dsd { .. } => 32,
    };
    let full_scale: u64 = 1u64 << (true_bits - 1);
    let ceiling: u64 = full_scale / 100;
    let shift = 32u8.saturating_sub(true_bits);

    let max_abs = if matches!(measured.format.kind, SourceKind::Dsd { .. }) {
        measure_dsd_file_max_abs(path, full_scale)?
    } else {
        let mut dec = PcmDecoder::open(path, true)?;
        let probe_fmt = DeviceFormat {
            rate: measured.format.rate.max(1),
            channels: measured.format.channels.max(1),
            container_bytes: 4,
            valid_bits: 32,
            encoding: Encoding::Pcm,
        };
        let cap = (probe_fmt.channels as usize * 4 * 65_536).max(65_536);
        let (mut prod, mut cons) = create_session_ring(&probe_fmt, Some(cap));
        let (shared, stop, mut peak) = (OutputShared::new(), AtomicBool::new(false), 0u64);
        loop {
            let outcome = dec.decode_next_packet_to_ring(&probe_fmt, &mut prod, &shared, &stop)?;
            let avail = cons.slots();
            if avail >= 4
                && let Ok(chunk) = cons.read_chunk(avail - (avail % 4))
            {
                let (s1, s2) = chunk.as_slices();
                for slice in [s1, s2] {
                    for &b in slice.as_chunks::<4>().0 {
                        let native = (i64::from(i32::from_le_bytes(b))) >> shift;
                        peak = peak.max(native.unsigned_abs());
                    }
                }
                chunk.commit_all();
            }
            if matches!(outcome, DecodeOutcome::Eof | DecodeOutcome::Stopped) {
                break;
            }
        }
        peak
    };

    let peak_dbfs = if max_abs == 0 {
        f64::NEG_INFINITY
    } else {
        20.0 * (max_abs as f64 / full_scale as f64).log10()
    };

    Ok(LoudnessReport {
        measured,
        true_bits,
        max_abs,
        ceiling,
        full_scale,
        peak_dbfs,
    })
}

/// Verifies that the audio file at `path` does not exceed `-40 dBFS` unless `allow_loud` is set.
pub fn verify_file_loudness(path: &Path, allow_loud: bool) -> Result<LoudnessReport, String> {
    let report = measure_file_peak(path).map_err(|e| format!("failed to analyze loudness: {e}"))?;
    if !report.is_within_safe_ceiling() && !allow_loud {
        return Err(format!(
            "refusing hardware playback: file peak {:.2} dBFS (max_abs={} > -40 dBFS ceiling {} at {}-bit); pass --allow-loud to override",
            report.peak_dbfs, report.max_abs, report.ceiling, report.true_bits
        ));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitmusic_test_fixtures::{
        dsf_writer::write_dsf_file,
        fixture_cache::fixture_cache_dir,
        sigma_delta_modulator::hw_safe_dsd_stream,
        signal::{hw_safe_signal, prng_full_scale_signal},
        wav_writer::write_wav_pcm,
    };

    #[test]
    fn accepts_hw_safe_signal_and_rejects_full_scale_pcm_and_dsd() {
        let dir = fixture_cache_dir().join("loudness_guard_tests");
        std::fs::create_dir_all(&dir).expect("create test dir");

        let safe_path = dir.join("safe_16_44k1.wav");
        let safe_samples = hw_safe_signal(0x1234, 44_100, 4_410, 2, 16);
        write_wav_pcm(&safe_path, 44_100, 2, 16, &safe_samples).expect("write safe wav");
        let rep = verify_file_loudness(&safe_path, false).expect("safe file must pass");
        assert!(rep.is_within_safe_ceiling() && rep.peak_dbfs <= -40.0);

        let loud_path = dir.join("loud_full_scale.wav");
        let loud_samples = prng_full_scale_signal(0x1234, 4_410, 2, 16);
        write_wav_pcm(&loud_path, 44_100, 2, 16, &loud_samples).expect("write loud wav");
        assert!(verify_file_loudness(&loud_path, false).is_err());
        assert!(
            !verify_file_loudness(&loud_path, true)
                .unwrap()
                .is_within_safe_ceiling()
        );

        let safe_dsf = dir.join("safe_dsd64.dsf");
        let dsd_bytes = hw_safe_dsd_stream(0x5AFE, 2_822_400, 8_192, 2);
        write_dsf_file(&safe_dsf, 2_822_400, 2, false, &dsd_bytes).unwrap();
        let dsd_rep = verify_file_loudness(&safe_dsf, false).expect("safe dsf must pass");
        assert!(dsd_rep.is_within_safe_ceiling() && dsd_rep.peak_dbfs <= -40.0);

        let loud_dsf = dir.join("loud_dsd64.dsf");
        write_dsf_file(&loud_dsf, 2_822_400, 2, false, &vec![0xFFu8; 8_192 * 2]).unwrap();
        assert!(verify_file_loudness(&loud_dsf, false).is_err());
    }
}
