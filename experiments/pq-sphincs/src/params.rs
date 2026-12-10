/// Runtime parameter set. Everything is derived from these six values, so
/// experimental sets (reduced signing budgets, non-FIPS w) are plain struct
/// literals rather than new type instantiations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Params {
    /// Hash output length in bytes.
    pub n: usize,
    /// Height of the hypertree.
    pub full_height: u32,
    /// Number of subtree layers.
    pub d: u32,
    /// Height of each FORS tree (log t).
    pub fors_height: u32,
    /// Number of FORS trees (k).
    pub fors_trees: u32,
    /// Winternitz parameter.
    pub w: u32,
}

impl Params {
    pub const fn shake_128s() -> Self {
        Params { n: 16, full_height: 63, d: 7, fors_height: 12, fors_trees: 14, w: 16 }
    }

    pub const fn shake_128f() -> Self {
        Params { n: 16, full_height: 66, d: 22, fors_height: 6, fors_trees: 33, w: 16 }
    }

    /// SLH-DSA-*-128-24 from NIST SP 800-230 ipd (April 2026): the
    /// category-1 reduced-budget set (2^24 signatures per key), single-layer
    /// hypertree, w = 4 for cheap verification. 3,856 B signatures.
    pub const fn slh_dsa_128_24() -> Self {
        Params { n: 16, full_height: 22, d: 1, fors_height: 24, fors_trees: 6, w: 4 }
    }

    pub const fn fd24_h5() -> Self {
        Params { n: 16, full_height: 40, d: 5, fors_height: 12, fors_trees: 13, w: 16 }
    }

    pub const fn fd24_i12() -> Self {
        Params { n: 16, full_height: 44, d: 4, fors_height: 16, fors_trees: 8, w: 16 }
    }

    pub fn validate(&self) {
        assert!(self.n <= 32, "n larger than the address padding assumes");
        assert!(
            self.w.is_power_of_two() && (4..=256).contains(&self.w),
            "base_w handles log2(w) in 2..=8"
        );
        assert_eq!(self.full_height % self.d, 0, "d must divide full_height");
        assert!(self.tree_height() * (self.d - 1) <= 64, "tree index must fit in u64");
    }

    pub fn tree_height(&self) -> u32 {
        self.full_height / self.d
    }

    pub fn logw(&self) -> u32 {
        self.w.trailing_zeros()
    }

    pub fn wots_len1(&self) -> usize {
        (8 * self.n).div_ceil(self.logw() as usize)
    }

    /// len2 = floor(log_w(len1 * (w - 1))) + 1, i.e. the number of base-w
    /// digits of the maximum checksum value.
    pub fn wots_len2(&self) -> usize {
        let mut x = self.wots_len1() as u64 * (self.w as u64 - 1);
        let mut digits = 0;
        while x > 0 {
            x /= self.w as u64;
            digits += 1;
        }
        digits
    }

    pub fn wots_len(&self) -> usize {
        self.wots_len1() + self.wots_len2()
    }

    pub fn wots_bytes(&self) -> usize {
        self.wots_len() * self.n
    }

    pub fn fors_msg_bytes(&self) -> usize {
        (self.fors_height as usize * self.fors_trees as usize).div_ceil(8)
    }

    pub fn fors_bytes(&self) -> usize {
        (self.fors_height as usize + 1) * self.fors_trees as usize * self.n
    }

    pub fn sig_bytes(&self) -> usize {
        self.n
            + self.fors_bytes()
            + self.d as usize * self.wots_bytes()
            + self.full_height as usize * self.n
    }

    pub fn pk_bytes(&self) -> usize {
        2 * self.n
    }

    pub fn sk_bytes(&self) -> usize {
        4 * self.n
    }

    /// Seed length consumed by `seed_keypair`: SK.seed || SK.prf || PK.seed.
    pub fn seed_bytes(&self) -> usize {
        3 * self.n
    }
}
