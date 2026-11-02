// SPDX-License-Identifier: GPL-3.0-or-later

use md5::{Digest, Md5};

/// Deterministic SplitMix64 pseudo-random number generator.
/// Used as an independent signal source for bit-perfect audio fixtures.
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Generates a signed PCM sample right-aligned to `bits` (16, 24, or 32).
    pub fn next_pcm_sample(&mut self, bits: u8) -> i32 {
        let raw = self.next_u64() as i32;
        match bits {
            16 => (raw >> 16) as i16 as i32,
            24 => raw >> 8,
            32 => raw,
            _ => panic!("unsupported PCM bit depth: {bits}"),
        }
    }
}

/// Computes the native little-endian PCM MD5 directly from right-aligned integer samples.
///
/// This oracle is completely independent of `engine-core`'s sample packer and hash tap.
/// - 16-bit: 2 bytes little-endian per sample
/// - 24-bit: 3 bytes little-endian per sample
/// - 32-bit: 4 bytes little-endian per sample
#[must_use]
pub fn compute_native_pcm_md5(samples: &[i32], bits: u8) -> [u8; 16] {
    let mut hasher = Md5::new();
    let mut chunk = [0u8; 4096];
    let mut pos = 0usize;

    match bits {
        16 => {
            for &s in samples {
                let bytes = (s as i16).to_le_bytes();
                if pos + 2 > chunk.len() {
                    hasher.update(&chunk[..pos]);
                    pos = 0;
                }
                chunk[pos..pos + 2].copy_from_slice(&bytes);
                pos += 2;
            }
        }
        24 => {
            for &s in samples {
                let bytes = s.to_le_bytes();
                if pos + 3 > chunk.len() {
                    hasher.update(&chunk[..pos]);
                    pos = 0;
                }
                chunk[pos..pos + 3].copy_from_slice(&bytes[..3]);
                pos += 3;
            }
        }
        32 => {
            for &s in samples {
                let bytes = s.to_le_bytes();
                if pos + 4 > chunk.len() {
                    hasher.update(&chunk[..pos]);
                    pos = 0;
                }
                chunk[pos..pos + 4].copy_from_slice(&bytes);
                pos += 4;
            }
        }
        _ => panic!("unsupported PCM bit depth for MD5: {bits}"),
    }

    if pos > 0 {
        hasher.update(&chunk[..pos]);
    }
    hasher.finalize().into()
}
