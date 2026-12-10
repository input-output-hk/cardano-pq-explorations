//! The base scheme a KES period is built on.
//!
//! In the MMM sum composition each leaf covers exactly one period, but it
//! signs every header produced during that period, so the leaf scheme must be
//! many-time. That is the role Ed25519 plays in `Sum6KES` today, and the
//! reason bare WOTS+ cannot take it (PQ-PRAOS §2b).

use zeroize::Zeroize;

/// A many-time signature scheme used for the duration of one KES period.
pub trait PeriodScheme {
    type SecretKey;
    type PublicKey: Clone + PartialEq;
    type Signature: Clone;

    /// Human-readable name, used in benchmark output.
    const NAME: &'static str;

    /// Deterministic key generation. The same seed must yield the same
    /// keypair in every implementation, otherwise a signer cannot regenerate
    /// a subtree it erased.
    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey);

    /// Runtime cap on key-generation threads per period. Schemes without
    /// parallel keygen may use fewer threads. This never changes key bytes.
    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self::SecretKey, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        Self::keygen(seed)
    }

    /// Takes `&mut` because a hash-based leaf spends a one-time key per
    /// signature. Ed25519 and ML-DSA ignore it: signing is pure for them.
    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature;

    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool;

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8>;

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8>;

    /// Regenerate a key with the first `spent` leaf indices unavailable.
    ///
    /// Ed25519 and ML-DSA sign statelessly, so the default ignores `spent`.
    /// A hash-based leaf must not: regenerating from the seed alone would
    /// reset its one-time counter, and the next signature would reuse a spent
    /// key. For slot-indexed leaves, `spent` is the last signed slot plus one
    /// (zero means unused), including skipped slots. Used by `sum_cached`
    /// when rebuilding a key from its compact form.
    fn keygen_at(seed: &[u8; 32], spent: u32) -> (Self::SecretKey, Self::PublicKey) {
        let _ = spent;
        Self::keygen(seed)
    }

    /// Restore progress with runtime keygen scheduling. The default keeps
    /// the scheme's progress-preserving restoration, even without parallelism.
    fn keygen_at_with_threads(
        seed: &[u8; 32], spent: u32, threads: usize,
    ) -> (Self::SecretKey, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        Self::keygen_at(seed, spent)
    }

    /// Exclusive upper bound of unavailable leaf indices; zero if unused.
    /// A signature count for counter-based leaves, last slot plus one for
    /// slot-indexed leaves, and always zero for stateless schemes.
    fn spent(_sk: &Self::SecretKey) -> u32 {
        0
    }

    /// Prepare public signing data without consuming a slot.
    fn prepare_slot(_sk: &mut Self::SecretKey, _slot: u32) {}

    /// Sign at a given slot offset within the current period. Slot-indexed
    /// leaves require this entry point; other leaves ignore the offset.
    /// Persist the updated key state before releasing the signature.
    fn sign_slot(sk: &mut Self::SecretKey, slot: u32, msg: &[u8]) -> Self::Signature {
        let _ = slot;
        Self::sign(sk, msg)
    }

    /// Verify at the slot offset derived from the header, not the signature.
    fn verify_slot(pk: &Self::PublicKey, slot: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        let _ = slot;
        Self::verify(pk, msg, sig)
    }
}

/// Optional per-period public precomputation. Implementations must return
/// only public data here, never a seed or other signing secret.
pub trait PublicCacheScheme: PeriodScheme {
    type PublicCache;

    /// Consume the key, retaining its public precomputation and dropping its
    /// signing secrets. Used after computing a future period's public key.
    fn into_public_cache(sk: Self::SecretKey) -> Self::PublicCache;

    /// Restore a signer from a period seed and in-memory public data created
    /// by `into_public_cache`. Preserve `spent` when restoring saved state.
    fn keygen_from_public_cache(
        seed: &[u8; 32], spent: u32, cache: Self::PublicCache,
    ) -> (Self::SecretKey, Self::PublicKey);
}

/// Ed25519, matching what mainnet runs today. Present as the baseline: a
/// `Sum6` over this leaf must reproduce the 448 B signature of `Sum6KES`.
pub struct Ed25519Leaf;

impl PeriodScheme for Ed25519Leaf {
    type SecretKey = ed25519_dalek::SigningKey;
    type PublicKey = ed25519_dalek::VerifyingKey;
    type Signature = ed25519_dalek::Signature;

    const NAME: &'static str = "Ed25519";

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        let sk = ed25519_dalek::SigningKey::from_bytes(seed);
        let pk = sk.verifying_key();
        (sk, pk)
    }

    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature {
        use ed25519_dalek::Signer;
        sk.sign(msg)
    }

    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool {
        use ed25519_dalek::Verifier;
        pk.verify(msg, sig).is_ok()
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_bytes().to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        sig.to_bytes().to_vec()
    }
}

/// ML-DSA-44 (FIPS 204), the leaf for the lattice candidate of PQ-PRAOS §2b.
///
/// Keygen here seeds a CSPRNG rather than using FIPS 204's own seed
/// expansion. That is adequate for measuring sizes and speed, but a real
/// implementation should derive the keypair from the standard's 32-byte ξ so
/// that regeneration is reproducible across implementations, which is what
/// lets a signer erase and later recompute a subtree.
#[cfg(feature = "mldsa")]
pub struct MlDsa44Leaf;

/// ML-DSA public key held as bytes.
///
/// `fips204`'s own type implements neither `PartialEq` nor a borrowing
/// serializer, and the sum composition needs both: it compares public keys and
/// hashes them at every level.
#[cfg(feature = "mldsa")]
#[derive(Clone, PartialEq)]
pub struct MlDsaPk(pub [u8; fips204::ml_dsa_44::PK_LEN]);

#[cfg(feature = "mldsa")]
impl PeriodScheme for MlDsa44Leaf {
    type SecretKey = fips204::ml_dsa_44::PrivateKey;
    type PublicKey = MlDsaPk;
    type Signature = [u8; fips204::ml_dsa_44::SIG_LEN];

    const NAME: &'static str = "ML-DSA-44";

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        use fips204::traits::{KeyGen, SerDes};
        use rand_core::SeedableRng;

        let mut rng = rand_chacha::ChaCha20Rng::from_seed(*seed);
        let (pk, sk) =
            fips204::ml_dsa_44::KG::try_keygen_with_rng(&mut rng).expect("ML-DSA keygen");
        (sk, MlDsaPk(pk.into_bytes()))
    }

    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature {
        use fips204::traits::Signer;
        sk.try_sign(msg, &[]).expect("ML-DSA sign")
    }

    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool {
        use fips204::traits::{SerDes, Verifier};
        match fips204::ml_dsa_44::PublicKey::try_from_bytes(pk.0) {
            Ok(key) => key.verify(msg, sig, &[]),
            Err(_) => false,
        }
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.0.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        sig.to_vec()
    }
}

/// Expand one seed into the two child seeds of a sum node.
///
/// Prefix-tagged Blake2b-256, mirroring what `Sum6KES` does today. The
/// one-wayness of this expansion plus prompt erasure is what forward security
/// rests on (PQ-PRAOS §2b), so the child seeds must never be recoverable from
/// each other or from anything published.
pub fn expand_seed(seed: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    use blake2::digest::consts::U32;
    use blake2::{Blake2b, Digest};
    type Blake2b256 = Blake2b<U32>;

    let mut left = [0u8; 32];
    let mut right = [0u8; 32];

    let mut h = Blake2b256::new();
    h.update([0u8]);
    h.update(seed);
    left.copy_from_slice(&h.finalize());

    let mut h = Blake2b256::new();
    h.update([1u8]);
    h.update(seed);
    right.copy_from_slice(&h.finalize());

    (left, right)
}

/// Hash a pair of child public keys into the parent's public key.
pub fn hash_pair(left: &[u8], right: &[u8]) -> [u8; 32] {
    use blake2::digest::consts::U32;
    use blake2::{Blake2b, Digest};
    type Blake2b256 = Blake2b<U32>;

    let mut out = [0u8; 32];
    let mut h = Blake2b256::new();
    h.update(left);
    h.update(right);
    out.copy_from_slice(&h.finalize());
    out
}

/// A seed that zeroizes when dropped.
#[derive(Zeroize)]
#[zeroize(drop)]
pub struct SecretSeed(pub [u8; 32]);

/// A leaf wrapper that commits to the public key instead of exposing it:
/// the wrapped public key is `H(pk')`, and `pk'` rides in the signature.
///
/// This is the Merkle construction's one structural idea, hashing each
/// verification key
/// before it enters a tree, moved out of the tree construction and into the
/// leaf interface, where the untouched sum composition can use it. The sum
/// carries both children's public keys at every level, so for a leaf with a
/// large public key the innermost level is expensive: two full keys. Wrapped,
/// the innermost pair is two 32-byte hashes and the signer's own key travels
/// once, inside the signature.
///
/// The arithmetic of when it helps: plain, the innermost level costs
/// `2 * |pk|`; wrapped, it costs `|pk| + 64`. The wrapper wins exactly when
/// `|pk| > 64`. For ML-DSA-44 (1312 B) it saves 1248 B and brings `Sum6` to
/// 4116 B, within 192 B of the Merkle candidate while reusing all of the
/// existing composition; for Ed25519 (32 B) and LMS (56 B) it loses a few
/// bytes, and for the 64-byte XMSS key it is an exact wash.
///
/// Verification checks the commitment before the signature, so forging under
/// a substituted key requires a second preimage of the hash. The hash is
/// Blake2b-256 regardless of feature, matching `hash_pair` above: the
/// commitment is part of the composition, not of the leaf scheme.
pub struct Hashed<S: PeriodScheme>(core::marker::PhantomData<S>);

/// The wrapped signature: the inner signature plus the real public key.
pub struct HashedSig<S: PeriodScheme> {
    pub inner: S::Signature,
    pub vk: S::PublicKey,
}

impl<S: PeriodScheme> Clone for HashedSig<S> {
    fn clone(&self) -> Self {
        HashedSig {
            inner: self.inner.clone(),
            vk: self.vk.clone(),
        }
    }
}

/// `H(pk')`, the 32-byte commitment that stands in for the public key.
/// Public because the compact composition recomputes it during recovery.
pub fn commit_pk(pk_bytes: &[u8]) -> [u8; 32] {
    use blake2::digest::consts::U32;
    use blake2::{Blake2b, Digest};
    let mut h = Blake2b::<U32>::new();
    h.update(pk_bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&h.finalize());
    out
}

impl<S: PeriodScheme> PeriodScheme for Hashed<S> {
    /// The inner secret key plus the real public key, which every signature
    /// must carry.
    type SecretKey = (S::SecretKey, S::PublicKey);
    type PublicKey = [u8; 32];
    type Signature = HashedSig<S>;

    const NAME: &'static str = "hashed";

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }

    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self::SecretKey, Self::PublicKey) {
        let (sk, vk) = S::keygen_with_threads(seed, threads);
        let pk = commit_pk(&S::pk_bytes(&vk));
        ((sk, vk), pk)
    }

    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature {
        HashedSig {
            inner: S::sign(&mut sk.0, msg),
            vk: sk.1.clone(),
        }
    }

    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool {
        commit_pk(&S::pk_bytes(&sig.vk)) == *pk && S::verify(&sig.vk, msg, &sig.inner)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = S::sig_bytes(&sig.inner);
        out.extend_from_slice(&S::pk_bytes(&sig.vk));
        out
    }

    fn keygen_at(seed: &[u8; 32], spent: u32) -> (Self::SecretKey, Self::PublicKey) {
        Self::keygen_at_with_threads(seed, spent, 1)
    }

    fn keygen_at_with_threads(
        seed: &[u8; 32], spent: u32, threads: usize,
    ) -> (Self::SecretKey, Self::PublicKey) {
        let (sk, vk) = S::keygen_at_with_threads(seed, spent, threads);
        let pk = commit_pk(&S::pk_bytes(&vk));
        ((sk, vk), pk)
    }

    fn prepare_slot(sk: &mut Self::SecretKey, slot: u32) {
        S::prepare_slot(&mut sk.0, slot);
    }

    fn spent(sk: &Self::SecretKey) -> u32 {
        S::spent(&sk.0)
    }

    fn sign_slot(sk: &mut Self::SecretKey, slot: u32, msg: &[u8]) -> Self::Signature {
        HashedSig {
            inner: S::sign_slot(&mut sk.0, slot, msg),
            vk: sk.1.clone(),
        }
    }

    fn verify_slot(pk: &Self::PublicKey, slot: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        commit_pk(&S::pk_bytes(&sig.vk)) == *pk && S::verify_slot(&sig.vk, slot, msg, &sig.inner)
    }
}

impl<S: PublicCacheScheme> PublicCacheScheme for Hashed<S> {
    type PublicCache = (S::PublicCache, S::PublicKey);

    fn into_public_cache(sk: Self::SecretKey) -> Self::PublicCache {
        (S::into_public_cache(sk.0), sk.1)
    }

    fn keygen_from_public_cache(
        seed: &[u8; 32], spent: u32, cache: Self::PublicCache,
    ) -> (Self::SecretKey, Self::PublicKey) {
        let (sk, vk) = S::keygen_from_public_cache(seed, spent, cache.0);
        assert!(vk == cache.1, "restored public key disagrees with its cache");
        let pk = commit_pk(&S::pk_bytes(&vk));
        ((sk, vk), pk)
    }
}
