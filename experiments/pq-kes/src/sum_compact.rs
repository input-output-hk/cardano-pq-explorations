//! The compact sum composition: one sibling per level instead of a pair.
//!
//! `Sum`'s signature carries both children's public keys at every level
//! because its verification runs top-down: check `H(l, r)` against the
//! parent, descend into the period's side, never reconstruct anything. But
//! the own-side element is redundant, recomputable from the level below,
//! exactly as in a Merkle authentication path. This composition removes it:
//! verification runs bottom-up, *recovering* the public key from the
//! signature at each level and carrying only the sibling. `cardano-base` and
//! the `kes` crate ship the same idea as `CompactSumKES`, implemented there
//! for years but never deployed: mainnet's 448-byte `kes_signature` is the
//! plain `Sum6KES`.
//!
//! The recovery structure is `CompactSumKES`'s. The base case is not: there,
//! `CompactSingleKES` embeds the raw verification key in the signature and
//! `recompute` returns it as-is, which is free when the key is 32 bytes and
//! leaves the innermost *sibling* at full key size otherwise (5204 B over
//! ML-DSA). Here the base case composes with the hashed-pk wrapper instead:
//! the leaf's public key is `H(pk')`, `pk'` already rides in the wrapped
//! signature, and recovery recomputes the commitment, so the innermost
//! sibling is 32 bytes for any leaf. The result, for any leaf `S`:
//!
//! ```text
//!   |sig'| + |pk'| + D * 32
//! ```
//!
//! which at `D = 6` is 288 B over Ed25519 (the size of `cardano-base`'s
//! `CompactSum6KES`, implemented but not deployed: mainnet's `kes_signature`
//! is the plain composition's 448 B; not byte-compatible either way, since
//! the commitment adds a hash layer its format does not have), 3924 B over
//! ML-DSA-44 (exactly the Merkle
//! candidate, which this construction subsumes), 2756 B over XMSS or LMS
//! W = 4, and 1700 B over LMS W = 8, the smallest signature of any candidate.
//!
//! Key state, evolution and forward security are identical to `Sum`; only the
//! signature and verification differ.

use crate::leaf::{commit_pk, expand_seed, hash_pair, Hashed, HashedSig, PeriodScheme};
use crate::sum::Error;
use zeroize::Zeroize;

/// A KES whose verification *recovers* the public key from the signature,
/// which is what lets a parent carry one sibling instead of a pair.
pub trait CompactKes: Sized {
    type PublicKey: Clone + PartialEq;
    type Signature: Clone;

    const PERIODS: u32;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey);

    /// Cap keygen threads per period. Compositions retain this runtime
    /// setting for later regeneration; it does not affect keys or signatures.
    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        Self::keygen(seed)
    }
    fn sign(&mut self, msg: &[u8]) -> Self::Signature;

    /// Sign at the header's slot offset within the current period.
    fn sign_slot(&mut self, slot: u32, msg: &[u8]) -> Self::Signature {
        let _ = slot;
        self.sign(msg)
    }
    fn update(&mut self) -> Result<(), Error>;
    fn period(&self) -> u32;

    /// `Some(pk)` iff the signature is valid at `period`; the recovered key
    /// is authenticated by the caller hashing it up to a root it trusts.
    fn recover(period: u32, msg: &[u8], sig: &Self::Signature) -> Option<Self::PublicKey>;

    /// Recover while binding a slot-indexed leaf to the header's slot.
    fn recover_slot(
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> Option<Self::PublicKey> {
        let _ = slot;
        Self::recover(period, msg, sig)
    }

    fn verify(pk: &Self::PublicKey, period: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        Self::recover(period, msg, sig).as_ref() == Some(pk)
    }

    /// Supply the KES period and slot offset derived from the header and
    /// operational certificate, never from the signature.
    fn verify_slot(
        pk: &Self::PublicKey,
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> bool {
        Self::recover_slot(period, slot, msg, sig).as_ref() == Some(pk)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8>;
    fn sig_bytes(sig: &Self::Signature) -> Vec<u8>;
}

/// The base case: a hashed-pk leaf, whose commitment recovery is free. This
/// is the piece that distinguishes the family from `CompactSumKES`.
pub struct HashedLeaf<S: PeriodScheme> {
    sk: <Hashed<S> as PeriodScheme>::SecretKey,
}

impl<S: PeriodScheme> CompactKes for HashedLeaf<S> {
    type PublicKey = [u8; 32];
    type Signature = HashedSig<S>;

    const PERIODS: u32 = 1;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }

    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self, Self::PublicKey) {
        let (sk, pk) = Hashed::<S>::keygen_with_threads(seed, threads);
        (HashedLeaf { sk }, pk)
    }

    fn sign(&mut self, msg: &[u8]) -> Self::Signature {
        Hashed::<S>::sign(&mut self.sk, msg)
    }

    fn sign_slot(&mut self, slot: u32, msg: &[u8]) -> Self::Signature {
        Hashed::<S>::sign_slot(&mut self.sk, slot, msg)
    }

    fn update(&mut self) -> Result<(), Error> {
        Err(Error::Exhausted)
    }

    fn period(&self) -> u32 {
        0
    }

    fn recover(period: u32, msg: &[u8], sig: &Self::Signature) -> Option<Self::PublicKey> {
        (period == 0 && S::verify(&sig.vk, msg, &sig.inner))
            .then(|| commit_pk(&S::pk_bytes(&sig.vk)))
    }

    fn recover_slot(
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> Option<Self::PublicKey> {
        (period == 0 && S::verify_slot(&sig.vk, slot, msg, &sig.inner))
            .then(|| commit_pk(&S::pk_bytes(&sig.vk)))
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        Hashed::<S>::sig_bytes(sig)
    }
}

/// A signature from a compact node: the child's signature plus the sibling's
/// public key alone; the child's own key is recovered, not carried.
pub struct CompactSumSig<K: CompactKes> {
    pub inner: K::Signature,
    pub sibling: K::PublicKey,
}

impl<K: CompactKes> Clone for CompactSumSig<K> {
    fn clone(&self) -> Self {
        CompactSumSig {
            inner: self.inner.clone(),
            sibling: self.sibling.clone(),
        }
    }
}

/// Two instances of `K` glued into one scheme covering twice as many periods,
/// with the same key state as `Sum` and half the per-level signature bytes.
pub struct CompactSum<K: CompactKes> {
    keygen_threads: usize,
    current: K,
    period: u32,
    rhs_seed: Option<[u8; 32]>,
    lhs_pk: K::PublicKey,
    rhs_pk: K::PublicKey,
}

impl<K: CompactKes> CompactKes for CompactSum<K> {
    type PublicKey = [u8; 32];
    type Signature = CompactSumSig<K>;

    const PERIODS: u32 = 2 * K::PERIODS;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }

    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        let (lhs_seed, rhs_seed) = expand_seed(seed);
        let (lhs, lhs_pk) = K::keygen_with_threads(&lhs_seed, threads);
        let (_rhs, rhs_pk) = K::keygen_with_threads(&rhs_seed, threads);
        let pk = hash_pair(&K::pk_bytes(&lhs_pk), &K::pk_bytes(&rhs_pk));
        (
            CompactSum {
                keygen_threads: threads,
                current: lhs,
                period: 0,
                rhs_seed: Some(rhs_seed),
                lhs_pk,
                rhs_pk,
            },
            pk,
        )
    }

    fn sign(&mut self, msg: &[u8]) -> Self::Signature {
        let sibling = if self.period < K::PERIODS {
            self.rhs_pk.clone()
        } else {
            self.lhs_pk.clone()
        };
        CompactSumSig {
            inner: self.current.sign(msg),
            sibling,
        }
    }

    fn sign_slot(&mut self, slot: u32, msg: &[u8]) -> Self::Signature {
        let sibling = if self.period < K::PERIODS {
            self.rhs_pk.clone()
        } else {
            self.lhs_pk.clone()
        };
        CompactSumSig {
            inner: self.current.sign_slot(slot, msg),
            sibling,
        }
    }

    fn update(&mut self) -> Result<(), Error> {
        let next = self.period + 1;
        if next >= Self::PERIODS {
            return Err(Error::Exhausted);
        }
        if next == K::PERIODS {
            let mut seed = self.rhs_seed.take().ok_or(Error::Exhausted)?;
            let (rhs, _) = K::keygen_with_threads(&seed, self.keygen_threads);
            seed.zeroize();
            self.current = rhs;
        } else {
            self.current.update()?;
        }
        self.period = next;
        Ok(())
    }

    fn period(&self) -> u32 {
        self.period
    }

    fn recover(period: u32, msg: &[u8], sig: &Self::Signature) -> Option<Self::PublicKey> {
        if period >= Self::PERIODS {
            return None;
        }
        let (own, l, r);
        if period < K::PERIODS {
            own = K::recover(period, msg, &sig.inner)?;
            (l, r) = (&own, &sig.sibling);
        } else {
            own = K::recover(period - K::PERIODS, msg, &sig.inner)?;
            (l, r) = (&sig.sibling, &own);
        }
        Some(hash_pair(&K::pk_bytes(l), &K::pk_bytes(r)))
    }

    fn recover_slot(
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> Option<Self::PublicKey> {
        if period >= Self::PERIODS {
            return None;
        }
        let own = K::recover_slot(period % K::PERIODS, slot, msg, &sig.inner)?;
        let (l, r) = if period < K::PERIODS {
            (&own, &sig.sibling)
        } else {
            (&sig.sibling, &own)
        };
        Some(hash_pair(&K::pk_bytes(l), &K::pk_bytes(r)))
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = K::sig_bytes(&sig.inner);
        out.extend_from_slice(&K::pk_bytes(&sig.sibling));
        out
    }
}

// The aliases carry the `Hashed` prefix to keep the family visibly distinct
// from `cardano-base`'s `CompactSum6Kes`, whose base case embeds the raw key.
pub type HashedCompactSum1<S> = CompactSum<HashedLeaf<S>>;
pub type HashedCompactSum2<S> = CompactSum<HashedCompactSum1<S>>;
pub type HashedCompactSum3<S> = CompactSum<HashedCompactSum2<S>>;
pub type HashedCompactSum4<S> = CompactSum<HashedCompactSum3<S>>;
pub type HashedCompactSum5<S> = CompactSum<HashedCompactSum4<S>>;
/// 64 periods, the depth mainnet uses.
pub type HashedCompactSum6<S> = CompactSum<HashedCompactSum5<S>>;
