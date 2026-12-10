//! SPHINCS+C parameter sets (params-sphincs-shake-128s.h in the fork).

use crate::params::Params;

pub const COUNTER_SIZE: usize = 4;

/// SPHINCS+C parameters: the base tuple plus the two grinding conditions.
/// `wots_zero_bits` is the number of trailing digest bits that must be zero
/// (the partial digit left over when log2(w) does not divide 8n);
/// `fors_zero_last_bits` is log2(t') for the removed FORS tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamsC {
    pub base: Params,
    pub wots_zero_bits: u32,
    pub fors_zero_last_bits: u32,
}

impl ParamsC {
    /// The fork's compressed 128s set (paper Table 2): w = 128, 18 zero
    /// bits replacing the tenth FORS tree. 6304-byte signatures.
    pub const fn shake_128s() -> Self {
        ParamsC {
            base: Params {
                n: 16,
                full_height: 66,
                d: 11,
                fors_height: 13,
                fors_trees: 9,
                w: 128,
            },
            wots_zero_bits: 2,
            fors_zero_last_bits: 18,
        }
    }

    /// The fork's 128f set (paper Table 2): w = 16, no partial digit,
    /// t' = 2^8. 14904-byte signatures.
    pub const fn shake_128f() -> Self {
        ParamsC {
            base: Params {
                n: 16,
                full_height: 63,
                d: 21,
                fors_height: 9,
                fors_trees: 19,
                w: 16,
            },
            wots_zero_bits: 0,
            fors_zero_last_bits: 8,
        }
    }

    pub fn validate(&self) {
        let p = &self.base;
        assert!(p.n <= 32);
        assert!(p.w.is_power_of_two() && p.logw() <= 8);
        assert_eq!(p.full_height % p.d, 0);
        assert!(p.tree_height() * (p.d - 1) <= 64);
        // The zero bits are exactly the digest bits not consumed by digits.
        assert_eq!(
            self.wots_zero_bits as usize,
            8 * p.n - self.wots_len() * p.logw() as usize
        );
        assert!(self.wots_zero_bits < 8, "zero chains (z > 0) not implemented");
    }

    /// Number of chains: len1 only, no checksum chains.
    pub fn wots_len(&self) -> usize {
        8 * self.base.n / self.base.logw() as usize
    }

    /// The fixed digit sum S_{w,n} = floor(len * (w-1) / 2).
    pub fn wanted_checksum(&self) -> u32 {
        (self.wots_len() as u32 * (self.base.w - 1)) / 2
    }

    pub fn wots_bytes(&self) -> usize {
        self.wots_len() * self.base.n
    }

    pub fn fors_zeroed_bytes(&self) -> usize {
        (self.fors_zero_last_bits as usize).div_ceil(8)
    }

    /// Mask selecting the trailing zero bits in the digest's last byte
    /// (the fork's `~0U << (8 - WOTS_ZERO_BITS)` applied to one byte).
    pub fn wots_zero_mask(&self) -> u8 {
        if self.wots_zero_bits == 0 {
            0
        } else {
            !0u8 << (8 - self.wots_zero_bits)
        }
    }

    /// Grinding budgets, exactly the fork's MAX_HASH_TRIALS_{WOTS,FORS}.
    pub fn max_wots_trials(&self) -> u32 {
        1 << 20
    }

    pub fn max_fors_trials(&self) -> u32 {
        1 << (self.fors_zero_last_bits + 10)
    }

    pub fn sig_bytes(&self) -> usize {
        let p = &self.base;
        p.n + COUNTER_SIZE
            + p.fors_bytes()
            + p.d as usize
                * (self.wots_bytes() + p.tree_height() as usize * p.n + COUNTER_SIZE)
    }

    pub fn pk_bytes(&self) -> usize {
        self.base.pk_bytes()
    }

    pub fn sk_bytes(&self) -> usize {
        self.base.sk_bytes()
    }

    pub fn seed_bytes(&self) -> usize {
        self.base.seed_bytes()
    }
}
