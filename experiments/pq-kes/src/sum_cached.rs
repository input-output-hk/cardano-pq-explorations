//! The sum composition with a public vk cache: uniform-cost evolution, and a
//! startup rebuild from the compact key format.
//!
//! `Sum::update` at the boundary of level `k` regenerates the whole right
//! subtree of `2^(k-1)` periods, because the key stores only a seed and a vk
//! pair per level and the subtree's internal vk pairs travel in future
//! signatures. `cardano-base` and the `kes` crate do the same. For an Ed25519
//! leaf the worst boundary costs half a 772 us keygen; for an XMSS leaf it
//! costs half of ~13.5 s, on the forging node, at a period boundary.
//!
//! Everything being regenerated is public, which makes the fix cheap. This
//! variant retains the vk of every leaf and the hash of every internal node,
//! and evolution then needs exactly one leaf keygen at any boundary: the seeds
//! expand down to the new leaf in a handful of hashes, and every vk a future
//! signature will carry is already in the cache. Worst case and best case
//! collapse to the same cost.
//!
//! The cache never has to be serialized, which is the second thing this file
//! demonstrates. [`CompactKey`] holds exactly what a `cardano-base`-shaped key
//! stores: one seed and one vk pair per level, the leaf's seed, the period,
//! plus the leaf's progress (counter or last-signed slot plus one).
//! [`CachedSum::load`] rebuilds the full cache from that at startup, by
//! regenerating each pending subtree from its stored seed, for about one
//! keygen's cost, once per process. Signatures are byte-identical to
//! [`crate::sum::Sum`]'s: the cache changes when work happens, not what goes
//! on the wire.
//!
//! Forward security is unchanged. The cache is public data; the secrets are
//! the same per-level right-hand seeds, erased as they are consumed, and the
//! current leaf's seed, erased at each boundary.

use crate::leaf::{expand_seed, hash_pair, PeriodScheme, PublicCacheScheme};
use crate::sum::{Error, Kes};
use zeroize::{Zeroize, Zeroizing};

/// The vk of every leaf. `None` only for past positions of a rebuilt key.
type LeafCache<S> = Vec<Option<<S as PeriodScheme>::PublicKey>>;
/// The hash of every internal node, one vec per height, root last.
type NodeCache = Vec<Vec<Option<[u8; 32]>>>;

/// Select whether to retain each future period's public precomputation.
/// A policy cache must contain public data only.
pub trait PeriodCachePolicy<S: PeriodScheme> {
    type Cache;
    const RETAIN: bool;
    fn retain(sk: S::SecretKey) -> Self::Cache;
    fn restore(seed: &[u8; 32], cache: Self::Cache) -> (S::SecretKey, S::PublicKey);
}

/// Default: regenerate a period tree at its boundary.
pub struct RebuildPeriods;
impl<S: PeriodScheme> PeriodCachePolicy<S> for RebuildPeriods {
    type Cache = ();
    const RETAIN: bool = false;
    fn retain(_sk: S::SecretKey) {}
    fn restore(seed: &[u8; 32], _: ()) -> (S::SecretKey, S::PublicKey) {
        S::keygen(seed)
    }
}

/// Keep public per-period caches from initial key generation. Future keys'
/// secrets are still dropped; only their public precomputation survives.
pub struct RetainPublic;
impl<S: PublicCacheScheme> PeriodCachePolicy<S> for RetainPublic {
    type Cache = S::PublicCache;
    const RETAIN: bool = true;
    fn retain(sk: S::SecretKey) -> Self::Cache {
        S::into_public_cache(sk)
    }
    fn restore(seed: &[u8; 32], cache: Self::Cache) -> (S::SecretKey, S::PublicKey) {
        S::keygen_from_public_cache(seed, 0, cache)
    }
}

/// The sum composition over `2^D` periods, retaining the public tree.
pub struct CachedSum<S: PeriodScheme, const D: u32, P: PeriodCachePolicy<S> = RebuildPeriods> {
    keygen_threads: usize,
    period: u32,
    /// Seed of the current leaf. Erased at each boundary; kept while the
    /// period lasts so the compact form can be saved.
    leaf_seed: [u8; 32],
    leaf_sk: S::SecretKey,
    /// Optional next-period key, derived only from a future seed.
    prepared: Option<S::SecretKey>,
    /// Right-hand seed per level, indexed by bit position (0 = innermost).
    /// Erased as each is consumed. These plus `leaf_seed` are the secrets.
    rhs_seeds: Vec<Option<[u8; 32]>>,
    /// The cache: every leaf vk, and every internal node hash. Public data.
    /// `None` only for past positions of a key rebuilt from its compact form,
    /// which nothing ever reads.
    leaf_vks: LeafCache<S>,
    /// `nodes[i]` holds height `i + 1`; the last level is the root alone.
    nodes: NodeCache,
    root: [u8; 32],
    /// Public data for future periods only; consumed as each period begins.
    period_caches: Vec<Option<P::Cache>>,
}

/// A signature, byte-identical to the nested [`crate::sum::SumSig`]: the leaf
/// signature, the innermost vk pair, then a 32-byte hash pair per level above.
///
/// A separate Rust type only because `Sum6<S>::Signature` is recursively
/// nested (`SumSig<Sum<...>>`, one type per level) and a flat key cannot
/// construct type-level nesting whose depth is a const parameter. The wire
/// format is the same; in `cardano-base`, whose signatures are already flat
/// bytes, the cache would introduce no new signature type at all.
pub struct CachedSumSig<S: PeriodScheme> {
    pub inner: S::Signature,
    pub leaf_pair: (S::PublicKey, S::PublicKey),
    pub pairs: Vec<([u8; 32], [u8; 32])>,
}

impl<S: PeriodScheme> Clone for CachedSumSig<S> {
    fn clone(&self) -> Self {
        CachedSumSig {
            inner: self.inner.clone(),
            leaf_pair: self.leaf_pair.clone(),
            pairs: self.pairs.clone(),
        }
    }
}

/// A compact-form signature assembled from the cache: the leaf signature,
/// the leaf-level sibling, and one 32-byte sibling per level above. As with
/// [`CachedSumSig`], a distinct type for Rust reasons only: the bytes match
/// `CompactSum`'s exactly.
///
/// Byte-identical to [`crate::sum_compact::CompactSum`] over the same leaf
/// when `S` commits its public key (the `Hashed` wrapper), which is how the
/// compact base case is built: instantiate `CachedSum<Hashed<S>, D>` and the
/// cache's tree *is* the compact composition's tree.
pub struct CachedCompactSig<S: PeriodScheme> {
    pub inner: S::Signature,
    pub leaf_sibling: S::PublicKey,
    pub siblings: Vec<[u8; 32]>,
}

impl<S: PeriodScheme> Clone for CachedCompactSig<S> {
    fn clone(&self) -> Self {
        CachedCompactSig {
            inner: self.inner.clone(),
            leaf_sibling: self.leaf_sibling.clone(),
            siblings: self.siblings.clone(),
        }
    }
}

/// What the serialized key format holds, per the `SumKES` layout: the leaf
/// secret, one seed and one vk pair per level, and the period. The one
/// addition is the leaf's progress, which any stateful leaf forces on the
/// format regardless of caching.
///
/// Contains the same secrets as the key itself; zeroized on drop.
pub struct CompactKey<S: PeriodScheme> {
    pub period: u32,
    /// Unavailable leaf indices: counter, or last-signed slot plus one.
    /// Zero means unused; preserve this value when saving and restoring.
    pub spent: u32,
    pub leaf_seed: [u8; 32],
    pub rhs_seeds: Vec<Option<[u8; 32]>>,
    /// The two leaf vks under the innermost node of the current path.
    pub leaf_pair: (S::PublicKey, S::PublicKey),
    /// Hash pairs for levels 2..=D of the current path.
    pub node_pairs: Vec<([u8; 32], [u8; 32])>,
}

impl<S: PeriodScheme> Drop for CompactKey<S> {
    fn drop(&mut self) {
        self.leaf_seed.zeroize();
        for s in self.rhs_seeds.iter_mut().flatten() {
            s.zeroize();
        }
    }
}

/// Expand a seed into the `2^depth` leaf seeds under it, in leaf order,
/// mirroring the recursion of `Sum::keygen` exactly so that keys and
/// signatures match the nested composition byte for byte.
fn expand_into(seed: &[u8; 32], depth: u32, out: &mut [[u8; 32]]) {
    if depth == 0 {
        out[0] = *seed;
        return;
    }
    let (l, r) = expand_seed(seed);
    let l = Zeroizing::new(l);
    let r = Zeroizing::new(r);
    let half = out.len() / 2;
    expand_into(&l, depth - 1, &mut out[..half]);
    expand_into(&r, depth - 1, &mut out[half..]);
}

impl<S: PeriodScheme, const D: u32, P: PeriodCachePolicy<S>> CachedSum<S, D, P> {
    fn verify_at(
        pk: &[u8; 32],
        period: u32,
        slot: Option<u32>,
        msg: &[u8],
        sig: &CachedSumSig<S>,
    ) -> bool {
        if period >= Self::PERIODS || sig.pairs.len() != D as usize - 1 {
            return false;
        }

        // Fold bottom-up, checking at each level that the side the period
        // selects is the hash of the pair below: the same constraints the
        // nested Sum::verify checks top-down.
        let mut own = hash_pair(
            &S::pk_bytes(&sig.leaf_pair.0),
            &S::pk_bytes(&sig.leaf_pair.1),
        );
        for h in 2..=D {
            let (l, r) = sig.pairs[h as usize - 2];
            let side = if (period >> (h - 1)) & 1 == 0 { l } else { r };
            if own != side {
                return false;
            }
            own = hash_pair(&l, &r);
        }
        if own != *pk {
            return false;
        }

        let leaf_vk = if period & 1 == 0 {
            &sig.leaf_pair.0
        } else {
            &sig.leaf_pair.1
        };
        match slot {
            Some(slot) => S::verify_slot(leaf_vk, slot, msg, &sig.inner),
            None => S::verify(leaf_vk, msg, &sig.inner),
        }
    }

    fn empty_period_caches() -> Vec<Option<P::Cache>> {
        if P::RETAIN {
            (0..Self::PERIODS).map(|_| None).collect()
        } else {
            Vec::new()
        }
    }

    fn generate_period(&mut self, period: u32, seed: &[u8; 32]) -> (S::SecretKey, S::PublicKey) {
        if P::RETAIN {
            let cache = self.period_caches[period as usize]
                .take()
                .expect("future public cache retained");
            P::restore(seed, cache)
        } else {
            S::keygen_with_threads(seed, self.keygen_threads)
        }
    }

    /// Future public period caches still available. Prepared next-period
    /// data has already moved into that optional signer.
    pub fn cached_future_periods(&self) -> usize {
        self.period_caches.iter().filter(|c| c.is_some()).count()
    }

    /// Prepare the current period's public signing cache without signing.
    pub fn prepare_slot(&mut self, slot: u32) {
        S::prepare_slot(&mut self.leaf_sk, slot);
    }

    /// Build the next period before its boundary. This call is synchronous;
    /// the caller schedules it ahead of time. Repeated calls reuse the key.
    /// Saved compact state omits this optional cache and rebuilds after load.
    pub fn prepare_next_slot(&mut self, slot: u32) -> Result<(), Error> {
        let next = self.period + 1;
        if next >= Self::PERIODS {
            return Err(Error::Exhausted);
        }
        if self.prepared.is_none() {
            let t = next.trailing_zeros();
            let mut seed = Zeroizing::new(self.rhs_seeds[t as usize].ok_or(Error::Exhausted)?);
            for _ in (0..t).rev() {
                let (l, r) = expand_seed(&seed);
                let l = Zeroizing::new(l);
                let _r = Zeroizing::new(r);
                seed.zeroize();
                *seed = *l;
            }
            let (sk, vk) = self.generate_period(next, &seed);
            assert!(
                self.leaf_vks[next as usize].as_ref() == Some(&vk),
                "prepared leaf disagrees with the cache"
            );
            self.prepared = Some(sk);
        }
        S::prepare_slot(self.prepared.as_mut().unwrap(), slot);
        Ok(())
    }

    fn empty_cache() -> (LeafCache<S>, NodeCache) {
        assert!(D > 0 && D < 32, "cached sum depth outside 1..32");
        let leaf_vks = vec![None; 1 << D];
        let nodes = (1..=D).map(|h| vec![None; 1 << (D - h)]).collect();
        (leaf_vks, nodes)
    }

    /// Hash the cached children of the node at `height` covering `index`,
    /// filling `nodes`. Children must already be cached.
    fn hash_up(&mut self, height: u32, index: usize) {
        let node = if height == 1 {
            let l = self.leaf_vks[2 * index].as_ref().expect("left leaf cached");
            let r = self.leaf_vks[2 * index + 1]
                .as_ref()
                .expect("right leaf cached");
            hash_pair(&S::pk_bytes(l), &S::pk_bytes(r))
        } else {
            let below = &self.nodes[height as usize - 2];
            let l = below[2 * index].expect("left node cached");
            let r = below[2 * index + 1].expect("right node cached");
            hash_pair(&l, &r)
        };
        self.nodes[height as usize - 1][index] = Some(node);
    }

    /// Regenerate the subtree of `2^depth` leaves starting at `first_leaf`
    /// from its seed, filling the cache. This is the per-subtree unit of both
    /// keygen and the startup rebuild.
    fn fill_subtree(&mut self, seed: &[u8; 32], depth: u32, first_leaf: usize) {
        let mut seeds = Zeroizing::new(vec![[0u8; 32]; 1 << depth]);
        expand_into(seed, depth, &mut seeds);
        for (i, s) in seeds.iter().enumerate() {
            let index = first_leaf + i;
            // The retained variant already has the active leaf and its vk.
            if P::RETAIN && index == self.period as usize {
                continue;
            }
            let (sk, vk) = S::keygen_with_threads(s, self.keygen_threads);
            self.leaf_vks[index] = Some(vk);
            if P::RETAIN {
                assert!(
                    index > self.period as usize,
                    "only future periods may be cached"
                );
                self.period_caches[index] = Some(P::retain(sk));
            }
        }
        for s in seeds.iter_mut() {
            s.zeroize();
        }
        for h in 1..=depth {
            let first = first_leaf >> h;
            for j in 0..(1usize << (depth - h)) {
                self.hash_up(h, first + j);
            }
        }
    }

    /// The vk pair carried at `height` (2..=D) for the current period.
    fn node_pair(&self, height: u32) -> ([u8; 32], [u8; 32]) {
        let j = (self.period >> height) as usize;
        let below = &self.nodes[height as usize - 2];
        (
            below[2 * j].expect("path pair cached"),
            below[2 * j + 1].expect("path pair cached"),
        )
    }

    fn leaf_pair(&self) -> (S::PublicKey, S::PublicKey) {
        let j = (self.period >> 1) as usize;
        (
            self.leaf_vks[2 * j].clone().expect("leaf pair cached"),
            self.leaf_vks[2 * j + 1].clone().expect("leaf pair cached"),
        )
    }

    /// Sign in the compact composition's wire format: one sibling per level,
    /// read straight from the cache. Same secrets, same one-time-key
    /// consumption, 32 fewer bytes per level than [`CachedSum::sign`].
    pub fn sign_compact(&mut self, msg: &[u8]) -> CachedCompactSig<S> {
        let inner = S::sign(&mut self.leaf_sk, msg);
        self.compact_signature(inner)
    }

    /// Compact-form signing with an explicit slot offset from the header.
    pub fn sign_compact_slot(&mut self, slot: u32, msg: &[u8]) -> CachedCompactSig<S> {
        let inner = S::sign_slot(&mut self.leaf_sk, slot, msg);
        self.compact_signature(inner)
    }

    fn compact_signature(&self, inner: S::Signature) -> CachedCompactSig<S> {
        let p = self.period;
        let leaf_sibling = self.leaf_vks[(p ^ 1) as usize]
            .clone()
            .expect("sibling cached");
        let siblings = (2..=D)
            .map(|h| {
                let j = ((p >> (h - 1)) ^ 1) as usize;
                self.nodes[h as usize - 2][j].expect("sibling cached")
            })
            .collect();
        CachedCompactSig {
            inner,
            leaf_sibling,
            siblings,
        }
    }

    /// Serialization matching `CompactSum::sig_bytes` innermost-out.
    pub fn compact_sig_bytes(sig: &CachedCompactSig<S>) -> Vec<u8> {
        let mut out = S::sig_bytes(&sig.inner);
        out.extend_from_slice(&S::pk_bytes(&sig.leaf_sibling));
        for node in &sig.siblings {
            out.extend_from_slice(node);
        }
        out
    }

    /// The compact form: exactly the per-level seed-plus-vk-pair state of the
    /// serialized `SumKES` layout, plus the leaf progress.
    /// Persist this state before releasing a signature; loading an older
    /// snapshot cannot detect a rollback or coordinate another producer.
    pub fn save_compact(&self) -> CompactKey<S> {
        CompactKey {
            period: self.period,
            spent: S::spent(&self.leaf_sk),
            leaf_seed: self.leaf_seed,
            rhs_seeds: self.rhs_seeds.clone(),
            leaf_pair: self.leaf_pair(),
            node_pairs: (2..=D).map(|h| self.node_pair(h)).collect(),
        }
    }

    /// Rebuild a full key, cache included, from the compact form. The startup
    /// cost is regenerating every pending subtree from its stored seed, at
    /// most about one keygen, once per process; each stored vk pair is checked
    /// against what regeneration produces.
    pub fn load(c: &CompactKey<S>) -> (Self, [u8; 32]) {
        Self::load_with_threads(c, 1)
    }

    /// Restore with a caller-selected thread cap, independent of saved state.
    pub fn load_with_threads(c: &CompactKey<S>, threads: usize) -> (Self, [u8; 32]) {
        assert!(threads > 0, "keygen threads must be positive");
        let p = c.period;
        let (leaf_sk, leaf_vk) = S::keygen_at_with_threads(&c.leaf_seed, c.spent, threads);
        let (leaf_vks, nodes) = Self::empty_cache();

        let mut key = CachedSum {
            keygen_threads: threads,
            period: p,
            leaf_seed: c.leaf_seed,
            leaf_sk,
            prepared: None,
            rhs_seeds: c.rhs_seeds.clone(),
            leaf_vks,
            nodes,
            root: [0u8; 32],
            period_caches: Self::empty_period_caches(),
        };

        // The stored pairs cover both children of every node on the path;
        // write them into the cache, and check the leaf we regenerated is the
        // one the pair claims.
        let j = (p >> 1) as usize;
        key.leaf_vks[2 * j] = Some(c.leaf_pair.0.clone());
        key.leaf_vks[2 * j + 1] = Some(c.leaf_pair.1.clone());
        let own = if p & 1 == 0 {
            &c.leaf_pair.0
        } else {
            &c.leaf_pair.1
        };
        assert!(
            leaf_vk == *own,
            "regenerated leaf does not match the stored pair"
        );

        for h in 2..=D {
            let j = (p >> h) as usize;
            let (l, r) = c.node_pairs[h as usize - 2];
            key.nodes[h as usize - 2][2 * j] = Some(l);
            key.nodes[h as usize - 2][2 * j + 1] = Some(r);
        }

        // Regenerate every pending subtree from its seed. The subtree at bit
        // b is the sibling of the path node at height b, and its root must
        // come out equal to the sibling element the stored pair already put
        // in the cache.
        for b in 0..D {
            let Some(seed) = c.rhs_seeds[b as usize] else {
                continue;
            };
            let sibling = ((p >> b) ^ 1) as usize;
            let expected = if b == 0 {
                None // leaf vks compare below via the overwrite check
            } else {
                key.nodes[b as usize - 1][sibling]
            };
            let kept = if b == 0 {
                key.leaf_vks[sibling].clone()
            } else {
                None
            };
            key.fill_subtree(&seed, b, sibling << b);
            if let Some(expected) = expected {
                assert_eq!(
                    key.nodes[b as usize - 1][sibling],
                    Some(expected),
                    "pending subtree does not match its stored vk"
                );
            }
            if let Some(kept) = kept {
                assert!(
                    key.leaf_vks[sibling].as_ref() == Some(&kept),
                    "pending leaf does not match its stored vk"
                );
            }
        }

        // Fold the stored pairs to the root, checking each level's own side.
        let mut own = hash_pair(&S::pk_bytes(&c.leaf_pair.0), &S::pk_bytes(&c.leaf_pair.1));
        for h in 2..=D {
            let (l, r) = c.node_pairs[h as usize - 2];
            let side = if (p >> (h - 1)) & 1 == 0 { l } else { r };
            assert_eq!(own, side, "stored pair does not chain at height {h}");
            own = hash_pair(&l, &r);
        }
        key.root = own;

        (key, own)
    }
}

impl<S: PeriodScheme, const D: u32, P: PeriodCachePolicy<S>> Kes for CachedSum<S, D, P> {
    type PublicKey = [u8; 32];
    type Signature = CachedSumSig<S>;

    const PERIODS: u32 = 1 << D;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }

    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        let (leaf_vks, nodes) = Self::empty_cache();

        // The right-hand seeds along leaf 0's path, exactly as the nested
        // composition stores them.
        let mut rhs_seeds = vec![None; D as usize];
        let mut s = *seed;
        for b in (0..D).rev() {
            let (mut l, mut r) = expand_seed(&s);
            rhs_seeds[b as usize] = Some(r);
            s.zeroize();
            s = l;
            l.zeroize();
            r.zeroize();
        }
        let leaf_seed = s;
        s.zeroize();
        let (leaf_sk, vk) = S::keygen_with_threads(&leaf_seed, threads);

        let mut key = CachedSum {
            keygen_threads: threads,
            period: 0,
            leaf_seed,
            leaf_sk,
            prepared: None,
            rhs_seeds,
            leaf_vks,
            nodes,
            root: [0u8; 32],
            period_caches: Self::empty_period_caches(),
        };
        key.leaf_vks[0] = Some(vk);
        // Building the cache is the same work keygen already does to learn
        // the root; the difference is that it is kept.
        key.fill_subtree(seed, D, 0);
        key.root = key.nodes[D as usize - 1][0].expect("root computed");

        let root = key.root;
        (key, root)
    }

    fn sign(&mut self, msg: &[u8]) -> Self::Signature {
        CachedSumSig {
            inner: S::sign(&mut self.leaf_sk, msg),
            leaf_pair: self.leaf_pair(),
            pairs: (2..=D).map(|h| self.node_pair(h)).collect(),
        }
    }

    fn sign_slot(&mut self, slot: u32, msg: &[u8]) -> Self::Signature {
        CachedSumSig {
            inner: S::sign_slot(&mut self.leaf_sk, slot, msg),
            leaf_pair: self.leaf_pair(),
            pairs: (2..=D).map(|h| self.node_pair(h)).collect(),
        }
    }

    /// Advance the seed path and install one period key. The default policy
    /// regenerates its tree; RetainPublic moves in its saved public cache.
    fn update(&mut self) -> Result<(), Error> {
        let next = self.period + 1;
        if next >= Self::PERIODS {
            return Err(Error::Exhausted);
        }

        let t = next.trailing_zeros();
        let mut s = Zeroizing::new(self.rhs_seeds[t as usize].ok_or(Error::Exhausted)?);
        if let Some(seed) = &mut self.rhs_seeds[t as usize] {
            seed.zeroize();
        }
        self.rhs_seeds[t as usize] = None;

        // Descend into future periods only. No ancestor that can regenerate
        // the spent period survives the boundary.
        for b in (0..t).rev() {
            let (l, r) = expand_seed(&s);
            let l = Zeroizing::new(l);
            let r = Zeroizing::new(r);
            self.rhs_seeds[b as usize] = Some(*r);
            s.zeroize();
            *s = *l;
        }

        let leaf_sk = self.prepared.take().unwrap_or_else(|| {
            let (sk, vk) = self.generate_period(next, &s);
            assert!(
                self.leaf_vks[next as usize].as_ref() == Some(&vk),
                "regenerated leaf disagrees with the cache"
            );
            sk
        });
        self.leaf_seed.zeroize();
        self.leaf_seed = *s;
        self.leaf_sk = leaf_sk; // Drops and zeroizes the spent period key.
        self.period = next;
        Ok(())
    }

    fn period(&self) -> u32 {
        self.period
    }

    fn verify(pk: &Self::PublicKey, period: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        Self::verify_at(pk, period, None, msg, sig)
    }

    fn verify_slot(
        pk: &Self::PublicKey,
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> bool {
        Self::verify_at(pk, period, Some(slot), msg, sig)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    /// Innermost first: leaf signature, leaf vk pair, then one hash pair per
    /// level, matching the nested composition's serialization.
    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = S::sig_bytes(&sig.inner);
        out.extend_from_slice(&S::pk_bytes(&sig.leaf_pair.0));
        out.extend_from_slice(&S::pk_bytes(&sig.leaf_pair.1));
        for (l, r) in &sig.pairs {
            out.extend_from_slice(l);
            out.extend_from_slice(r);
        }
        out
    }
}

impl<S: PeriodScheme, const D: u32, P: PeriodCachePolicy<S>> Drop for CachedSum<S, D, P> {
    fn drop(&mut self) {
        self.leaf_seed.zeroize();
        for s in self.rhs_seeds.iter_mut().flatten() {
            s.zeroize();
        }
    }
}
