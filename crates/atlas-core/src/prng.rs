use sha2::{Digest, Sha256};

/// Deterministic counter-mode PRNG backed by SHA-256.
///
/// Uses integer-only rejection sampling so shuffles and selections are
/// bit-for-bit identical across architectures and compilers.
#[derive(Debug, Clone)]
pub struct Sha256Rng {
    seed: [u8; 32],
    counter: u64,
    buffer: [u8; 32],
    offset: usize,
}

impl Sha256Rng {
    pub fn from_domain_seed(domain: &str, seed_material: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(domain.as_bytes());
        hasher.update([0u8]);
        hasher.update(seed_material.as_bytes());
        let seed: [u8; 32] = hasher.finalize().into();
        Self {
            seed,
            counter: 0,
            buffer: [0u8; 32],
            offset: 32,
        }
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.offset + 4 > self.buffer.len() {
            let mut hasher = Sha256::new();
            hasher.update(self.seed);
            hasher.update(self.counter.to_le_bytes());
            self.buffer = hasher.finalize().into();
            self.counter = self.counter.wrapping_add(1);
            self.offset = 0;
        }
        let chunk: [u8; 4] = self.buffer[self.offset..self.offset + 4]
            .try_into()
            .expect("offset + 4 <= 32 checked above; qed");
        self.offset += 4;
        u32::from_le_bytes(chunk)
    }

    pub fn next_u64(&mut self) -> u64 {
        let lo = u64::from(self.next_u32());
        let hi = u64::from(self.next_u32());
        lo | (hi << 32)
    }

    /// Unbiased uniform integer in `0..bound` using rejection sampling.
    pub fn next_usize(&mut self, bound: usize) -> usize {
        assert!(bound > 0, "bound must be > 0");
        let bound_u64 = bound as u64;
        let threshold = (u64::MAX - bound_u64 + 1) % bound_u64;
        loop {
            let v = self.next_u64();
            if v >= threshold {
                return (v % bound_u64) as usize;
            }
        }
    }

    /// Deterministic Fisher-Yates shuffle (in-place).
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.next_usize(i + 1);
            slice.swap(i, j);
        }
    }
}
