//! Instrument the policy independently of expensive height-17 tree hashing.
use pq_kes::leaf::{Ed25519Leaf as E, Hashed, PeriodScheme, PublicCacheScheme};
use pq_kes::sum::Kes;
use pq_kes::sum_cached::{CachedSum, RetainPublic};
use pq_kes::sum_compact::{CompactKes, HashedCompactSum6};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

static BUILDS: AtomicUsize = AtomicUsize::new(0);
static RESTORES: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
struct Spy;
struct Secret {
    inner: <E as PeriodScheme>::SecretKey,
    pk: <E as PeriodScheme>::PublicKey,
}
impl Drop for Secret {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, SeqCst);
    }
}
impl PeriodScheme for Spy {
    type SecretKey = Secret;
    type PublicKey = <E as PeriodScheme>::PublicKey;
    type Signature = <E as PeriodScheme>::Signature;
    const NAME: &'static str = "instrumented Ed25519";
    fn keygen(seed: &[u8; 32]) -> (Secret, Self::PublicKey) {
        BUILDS.fetch_add(1, SeqCst);
        let (inner, pk) = E::keygen(seed);
        LIVE.fetch_add(1, SeqCst);
        (Secret { inner, pk }, pk)
    }
    fn sign(sk: &mut Secret, msg: &[u8]) -> Self::Signature {
        E::sign(&mut sk.inner, msg)
    }
    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool {
        E::verify(pk, msg, sig)
    }
    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        E::pk_bytes(pk)
    }
    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        E::sig_bytes(sig)
    }
}
impl PublicCacheScheme for Spy {
    // This cache is a public key, with no secret-bearing type inside it.
    type PublicCache = <E as PeriodScheme>::PublicKey;
    fn into_public_cache(sk: Secret) -> Self::PublicCache {
        sk.pk
    }
    fn keygen_from_public_cache(
        seed: &[u8; 32],
        spent: u32,
        cache: Self::PublicCache,
    ) -> (Secret, Self::PublicKey) {
        assert_eq!(spent, 0);
        RESTORES.fetch_add(1, SeqCst);
        let (inner, pk) = E::keygen(seed);
        assert_eq!(pk, cache);
        LIVE.fetch_add(1, SeqCst);
        (Secret { inner, pk }, pk)
    }
}

#[test]
fn future_secrets_are_dropped_and_every_boundary_restores_public_data_only() {
    type K = CachedSum<Hashed<Spy>, 6, RetainPublic>;
    type F = HashedCompactSum6<E>;
    let seed = [91; 32];
    let (mut key, pk) = K::keygen(&seed);
    let (mut full, fpk) = F::keygen(&seed);
    assert_eq!(pk, fpk);
    assert_eq!(BUILDS.load(SeqCst), 64);
    assert_eq!(LIVE.load(SeqCst), 1);
    for period in 0..64 {
        assert_eq!(key.cached_future_periods(), 63 - period as usize);
        assert_eq!(
            K::compact_sig_bytes(&key.sign_compact(b"header")),
            F::sig_bytes(&full.sign(b"header"))
        );
        let state = key.save_compact();
        for bit in 0..6 {
            assert_eq!(state.rhs_seeds[bit].is_some(), (period >> bit) & 1 == 0);
        }
        if period == 63 {
            break;
        }
        if period % 2 == 0 {
            key.prepare_next_slot(0).unwrap();
            key.prepare_next_slot(1).unwrap();
            assert_eq!(LIVE.load(SeqCst), 2);
            assert_eq!(key.cached_future_periods(), 62 - period as usize);
            let after = key.save_compact();
            assert_eq!(state.leaf_seed, after.leaf_seed);
            assert_eq!(state.rhs_seeds, after.rhs_seeds);
        }
        key.update().unwrap();
        full.update().unwrap();
        assert_eq!(
            BUILDS.load(SeqCst),
            64,
            "evolution must not run period keygen"
        );
        assert_eq!(RESTORES.load(SeqCst), period as usize + 1);
        assert_eq!(LIVE.load(SeqCst), 1, "spent-period secret must be dropped");
    }
    assert!(key.update().is_err());
    assert!(key.prepare_next_slot(0).is_err());
    drop(key);
    assert_eq!(LIVE.load(SeqCst), 0);
}
