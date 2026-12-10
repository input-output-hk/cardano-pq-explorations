//! PORS+FP parameter sets (Abri-Katz, eprint 2025/2069). The hypertree OTS
//! is WOTS+C (the paper's Table 6 / KN25 headline combination), so the
//! hypertree half of the parameters is a ParamsC whose FORS fields are
//! ignored.

use crate::params_c::{ParamsC, COUNTER_SIZE};
use crate::params::Params;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamsFp {
    /// Hypertree parameters (n, full_height, d, w, wots_zero_bits).
    /// `base.fors_height`, `base.fors_trees` and `fors_zero_last_bits`
    /// are unused: PORS+FP replaces FORS entirely.
    pub pc: ParamsC,
    /// Total leaves in the single PORS tree; any value >= 2 (need not be a
    /// power of two).
    pub t: u32,
    /// Subset size (secrets revealed per signature).
    pub k: u32,
    /// Maximum Octopus authentication-set size; the forced-pruning grind
    /// re-samples until |Octopus(I)| <= m_max.
    pub m_max: u32,
}

impl ParamsFp {
    /// Paper Table 2/6 "128s2": SPHINCS+C-128s hypertree, t = 2^17,
    /// k = 10, m_max = 103, tau ~ 1.13e-5. Combined signature 6096 B.
    pub const fn shake_128s2() -> Self {
        ParamsFp {
            pc: ParamsC {
                base: Params { n: 16, full_height: 66, d: 11, fors_height: 0, fors_trees: 0, w: 128 },
                wots_zero_bits: 2,
                fors_zero_last_bits: 0,
            },
            t: 1 << 17,
            k: 10,
            m_max: 103,
        }
    }

    /// Paper Table 2 "128s1" FTS geometry (t = 14*2^12, k = 14,
    /// m_max = 135, tau ~ 3.66e-4) on the SPHINCS+C-128s hypertree; used
    /// for the statistical tau validation (non-power-of-2 t).
    pub const fn shake_128s1_fts() -> Self {
        ParamsFp {
            pc: ParamsC {
                base: Params { n: 16, full_height: 66, d: 11, fors_height: 0, fors_trees: 0, w: 128 },
                wots_zero_bits: 2,
                fors_zero_last_bits: 0,
            },
            t: 14 * (1 << 12),
            k: 14,
            m_max: 135,
        }
    }

    pub fn validate(&self) {
        let p = &self.pc.base;
        assert!(p.n <= 32);
        assert!(p.w.is_power_of_two() && p.logw() <= 8);
        assert_eq!(p.full_height % p.d, 0);
        assert!(p.tree_height() * (p.d - 1) <= 64);
        assert_eq!(
            self.pc.wots_zero_bits as usize,
            8 * p.n - self.pc.wots_len() * p.logw() as usize
        );
        assert!(self.t >= 2, "PORS tree needs at least two leaves");
        assert!(self.k >= 1 && self.k <= self.t);
        assert!(self.m_max >= 1);
    }

    /// Tree height h = ceil(log2 t).
    pub fn tree_h(&self) -> u32 {
        32 - (self.t - 1).leading_zeros()
    }

    /// s = t - 2^(h-1): number of level-(h-1) positions whose children are
    /// leaves; positions >= s at that level hold leaves directly.
    pub fn s(&self) -> u32 {
        self.t - (1 << (self.tree_h() - 1))
    }

    /// FTS part: k secrets + m_max (padded) auth values + 4-byte counter.
    pub fn fts_bytes(&self) -> usize {
        (self.k as usize + self.m_max as usize) * self.pc.base.n + COUNTER_SIZE
    }

    pub fn sig_bytes(&self) -> usize {
        let p = &self.pc.base;
        p.n + self.fts_bytes()
            + p.d as usize
                * (self.pc.wots_bytes() + p.tree_height() as usize * p.n + COUNTER_SIZE)
    }

    pub fn pk_bytes(&self) -> usize {
        self.pc.pk_bytes()
    }

    pub fn sk_bytes(&self) -> usize {
        self.pc.sk_bytes()
    }

    pub fn seed_bytes(&self) -> usize {
        self.pc.seed_bytes()
    }
}
