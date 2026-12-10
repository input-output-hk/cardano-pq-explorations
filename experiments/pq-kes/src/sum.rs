//! The MMM sum composition, generic over the leaf scheme.
//!
//! This is deliberately written from the paper rather than adapted from
//! `kes-summed-ed25519`, whose `sum_kes!` macro is internal and hard-wired to
//! an Ed25519 leaf. Writing it generically is the point: PQ-PRAOS §2b claims
//! the ML-DSA candidate is nearly free precisely because the composition never
//! inspects the base scheme, and this crate is where that claim gets tested.
//!
//! One node combines two instances of a scheme covering T periods into one
//! covering 2T, publishing `H(vk_L, vk_R)` as its public key. A signature
//! therefore carries the active child's signature plus both child public
//! keys, which is what makes the size arithmetic of §2b come out the way it
//! does: only the innermost level carries real leaf public keys, every level
//! above it carries 32-byte hashes.

use crate::leaf::{expand_seed, hash_pair, PeriodScheme};

#[derive(Debug, PartialEq)]
pub enum Error {
    /// The key has been evolved past its last period.
    Exhausted,
}

/// A key-evolving signature scheme.
pub trait Kes: Sized {
    type PublicKey: Clone + PartialEq;
    type Signature: Clone;

    /// Number of periods this scheme covers.
    const PERIODS: u32;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey);

    /// Cap keygen threads per period. Compositions retain this runtime
    /// setting for later regeneration; it does not affect keys or signatures.
    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        Self::keygen(seed)
    }

    /// Sign with the current period's key. May be called many times per
    /// period: a pool signs every header it makes while the period lasts.
    ///
    /// Takes `&mut self` because a hash-based scheme consumes a one-time key
    /// per signature, so signing is a state change there even though it is
    /// not for Ed25519 or ML-DSA.
    fn sign(&mut self, msg: &[u8]) -> Self::Signature;

    /// Sign with the current period's key at the header's slot offset.
    /// Slot-indexed leaves require this method instead of `sign`.
    fn sign_slot(&mut self, slot: u32, msg: &[u8]) -> Self::Signature {
        let _ = slot;
        self.sign(msg)
    }

    /// Advance to the next period, erasing what the old one needed.
    fn update(&mut self) -> Result<(), Error>;

    fn period(&self) -> u32;

    fn verify(pk: &Self::PublicKey, period: u32, msg: &[u8], sig: &Self::Signature) -> bool;

    /// Both the relative KES period and the slot offset within it must be
    /// derived from the header and operational certificate by the caller.
    fn verify_slot(
        pk: &Self::PublicKey,
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> bool {
        let _ = slot;
        Self::verify(pk, period, msg, sig)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8>;

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8>;
}

/// A single-period scheme: the base case of the recursion.
pub struct Leaf<S: PeriodScheme> {
    sk: S::SecretKey,
}

impl<S: PeriodScheme> Kes for Leaf<S> {
    type PublicKey = S::PublicKey;
    type Signature = S::Signature;

    const PERIODS: u32 = 1;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }

    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self, Self::PublicKey) {
        let (sk, pk) = S::keygen_with_threads(seed, threads);
        (Leaf { sk }, pk)
    }

    fn sign(&mut self, msg: &[u8]) -> Self::Signature {
        S::sign(&mut self.sk, msg)
    }

    fn sign_slot(&mut self, slot: u32, msg: &[u8]) -> Self::Signature {
        S::sign_slot(&mut self.sk, slot, msg)
    }

    fn update(&mut self) -> Result<(), Error> {
        Err(Error::Exhausted)
    }

    fn period(&self) -> u32 {
        0
    }

    fn verify(pk: &Self::PublicKey, period: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        period == 0 && S::verify(pk, msg, sig)
    }

    fn verify_slot(
        pk: &Self::PublicKey,
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> bool {
        period == 0 && S::verify_slot(pk, slot, msg, sig)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        S::pk_bytes(pk)
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        S::sig_bytes(sig)
    }
}

/// A signature from a sum node: the child's signature plus both child public
/// keys, which the verifier needs because it holds only their hash.
pub struct SumSig<K: Kes> {
    pub inner: K::Signature,
    pub lhs_pk: K::PublicKey,
    pub rhs_pk: K::PublicKey,
}

// Derived `Clone` would demand `K: Clone`, i.e. that the *scheme* be
// cloneable, which is both unnecessary and wrong for a secret key. The
// signature's fields are cloneable by the trait bounds on `Kes`.
impl<K: Kes> Clone for SumSig<K> {
    fn clone(&self) -> Self {
        SumSig {
            inner: self.inner.clone(),
            lhs_pk: self.lhs_pk.clone(),
            rhs_pk: self.rhs_pk.clone(),
        }
    }
}

/// Two instances of `K` glued into one scheme covering twice as many periods.
pub struct Sum<K: Kes> {
    keygen_threads: usize,
    current: K,
    period: u32,
    /// Seed for the right-hand child, held until the boundary and erased once
    /// expanded. This is the whole of forward security: the left child is
    /// destroyed on switching and nothing retained can rebuild it.
    rhs_seed: Option<[u8; 32]>,
    lhs_pk: K::PublicKey,
    rhs_pk: K::PublicKey,
}

impl<K: Kes> Kes for Sum<K> {
    type PublicKey = [u8; 32];
    type Signature = SumSig<K>;

    const PERIODS: u32 = 2 * K::PERIODS;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }

    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        let (lhs_seed, rhs_seed) = expand_seed(seed);

        let (lhs, lhs_pk) = K::keygen_with_threads(&lhs_seed, threads);
        // The right child is generated only to learn its public key, then
        // dropped; the seed is what survives until the boundary.
        let (_rhs, rhs_pk) = K::keygen_with_threads(&rhs_seed, threads);

        let pk = hash_pair(&K::pk_bytes(&lhs_pk), &K::pk_bytes(&rhs_pk));

        (
            Sum {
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
        SumSig {
            inner: self.current.sign(msg),
            lhs_pk: self.lhs_pk.clone(),
            rhs_pk: self.rhs_pk.clone(),
        }
    }

    fn sign_slot(&mut self, slot: u32, msg: &[u8]) -> Self::Signature {
        SumSig {
            inner: self.current.sign_slot(slot, msg),
            lhs_pk: self.lhs_pk.clone(),
            rhs_pk: self.rhs_pk.clone(),
        }
    }

    fn update(&mut self) -> Result<(), Error> {
        let next = self.period + 1;
        if next >= Self::PERIODS {
            return Err(Error::Exhausted);
        }

        if next == K::PERIODS {
            // Boundary: expand the right child, erase the seed, and let the
            // left child drop.
            let mut seed = self.rhs_seed.take().ok_or(Error::Exhausted)?;
            let (rhs, _) = K::keygen_with_threads(&seed, self.keygen_threads);
            use zeroize::Zeroize;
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

    fn verify(pk: &Self::PublicKey, period: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        let computed = hash_pair(&K::pk_bytes(&sig.lhs_pk), &K::pk_bytes(&sig.rhs_pk));
        if &computed != pk {
            return false;
        }

        if period < K::PERIODS {
            K::verify(&sig.lhs_pk, period, msg, &sig.inner)
        } else {
            K::verify(&sig.rhs_pk, period - K::PERIODS, msg, &sig.inner)
        }
    }

    fn verify_slot(
        pk: &Self::PublicKey,
        period: u32,
        slot: u32,
        msg: &[u8],
        sig: &Self::Signature,
    ) -> bool {
        if period >= Self::PERIODS
            || hash_pair(&K::pk_bytes(&sig.lhs_pk), &K::pk_bytes(&sig.rhs_pk)) != *pk
        {
            return false;
        }
        if period < K::PERIODS {
            K::verify_slot(&sig.lhs_pk, period, slot, msg, &sig.inner)
        } else {
            K::verify_slot(&sig.rhs_pk, period - K::PERIODS, slot, msg, &sig.inner)
        }
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = K::sig_bytes(&sig.inner);
        out.extend_from_slice(&K::pk_bytes(&sig.lhs_pk));
        out.extend_from_slice(&K::pk_bytes(&sig.rhs_pk));
        out
    }
}

pub type Sum1<S> = Sum<Leaf<S>>;
pub type Sum2<S> = Sum<Sum1<S>>;
pub type Sum3<S> = Sum<Sum2<S>>;
pub type Sum4<S> = Sum<Sum3<S>>;
pub type Sum5<S> = Sum<Sum4<S>>;
/// 64 periods: the depth mainnet uses.
pub type Sum6<S> = Sum<Sum5<S>>;
pub type Sum7<S> = Sum<Sum6<S>>;
