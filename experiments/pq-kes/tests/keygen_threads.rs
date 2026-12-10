//! Scheduling must reach every regeneration without entering saved key state.
use pq_kes::leaf::{Ed25519Leaf as E, Hashed, PeriodScheme};
use pq_kes::sum::{Kes, Leaf, Sum};
use pq_kes::sum_cached::CachedSum;
use pq_kes::sum_compact::{CompactKes, CompactSum, HashedLeaf};
use std::sync::Mutex;

static CALLS: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
struct Recording;
impl PeriodScheme for Recording {
    type SecretKey = (<E as PeriodScheme>::SecretKey, u32);
    type PublicKey = <E as PeriodScheme>::PublicKey;
    type Signature = <E as PeriodScheme>::Signature;
    const NAME: &'static str = "recording Ed25519";

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }
    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self::SecretKey, Self::PublicKey) {
        Self::keygen_at_with_threads(seed, 0, threads)
    }
    fn keygen_at(seed: &[u8; 32], spent: u32) -> (Self::SecretKey, Self::PublicKey) {
        Self::keygen_at_with_threads(seed, spent, 1)
    }
    fn keygen_at_with_threads(
        seed: &[u8; 32],
        spent: u32,
        threads: usize,
    ) -> (Self::SecretKey, Self::PublicKey) {
        CALLS.lock().unwrap().push((threads, spent));
        let (sk, pk) = E::keygen(seed);
        ((sk, spent), pk)
    }
    fn spent(sk: &Self::SecretKey) -> u32 {
        sk.1
    }
    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature {
        sk.1 += 1;
        E::sign(&mut sk.0, msg)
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

fn take_calls() -> Vec<(usize, u32)> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

#[test]
fn flat_slot_xmss_parallel_keygen_preserves_keys_signatures_and_progress() {
    use pq_kes::slot_ots::{SlotXmss, SLOTS_PER_PERIOD};
    type S = SlotXmss<false>;
    let seed = [109; 32];
    let (mut serial, pk) = S::keygen(&seed);
    let (mut parallel, parallel_pk) = S::keygen_with_threads(&seed, 8);
    assert_eq!(pk, parallel_pk);
    for slot in [0, 16_384, SLOTS_PER_PERIOD - 1] {
        let expected = S::sign_slot(&mut serial, slot, b"header");
        let actual = S::sign_slot(&mut parallel, slot, b"header");
        assert_eq!(S::sig_bytes(&expected), S::sig_bytes(&actual));
        assert!(S::verify_slot(&pk, slot, b"header", &actual));
        assert!(!S::verify_slot(&pk, slot ^ 1, b"header", &actual));
    }
    // An uneven split must also preserve addresses and the saved slot guard.
    let (mut restored, restored_pk) = S::keygen_at_with_threads(&seed, 16_385, 3);
    assert_eq!(pk, restored_pk);
    assert_eq!(S::spent(&restored), 16_385);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        S::sign_slot(&mut restored, 16_384, b"reused slot")
    }))
    .is_err());
    let sig = S::sign_slot(&mut restored, 16_385, b"next slot");
    assert!(S::verify_slot(&pk, 16_385, b"next slot", &sig));
}

#[test]
#[should_panic(expected = "keygen threads must be positive")]
fn flat_slot_xmss_rejects_zero_threads() {
    use pq_kes::slot_ots::SlotXmss;
    SlotXmss::<false>::keygen_with_threads(&[0; 32], 0);
}

#[test]
fn scheduling_reaches_nested_and_cached_regeneration_and_can_change_on_load() {
    type N = Sum<Sum<Leaf<Recording>>>;
    type C = CompactSum<CompactSum<HashedLeaf<Recording>>>;
    type K = CachedSum<Hashed<Recording>, 2>;
    let seed = [42; 32];

    let (mut nested, npk) = N::keygen_with_threads(&seed, 7);
    assert_eq!(take_calls(), vec![(7, 0); 4]);
    let (mut compact, cpk) = C::keygen_with_threads(&seed, 5);
    assert_eq!(take_calls(), vec![(5, 0); 4]);
    let (mut cached, kpk) = K::keygen_with_threads(&seed, 3);
    assert_eq!(take_calls(), vec![(3, 0); 5]);
    assert_eq!(cpk, kpk);

    let (_, serial_npk) = N::keygen(&seed);
    assert_eq!(take_calls(), vec![(1, 0); 4]);
    assert_eq!(npk, serial_npk);
    let (_, serial_cpk) = C::keygen(&seed);
    assert_eq!(take_calls(), vec![(1, 0); 4]);
    assert_eq!(cpk, serial_cpk);

    for period in 1..4 {
        nested.update().unwrap();
        assert_eq!(take_calls(), vec![(7, 0); if period == 2 { 2 } else { 1 }]);
        compact.update().unwrap();
        assert_eq!(take_calls(), vec![(5, 0); if period == 2 { 2 } else { 1 }]);
        if period == 1 {
            cached.prepare_next_slot(0).unwrap();
            assert_eq!(take_calls(), vec![(3, 0)]);
            cached.update().unwrap();
            assert!(take_calls().is_empty());
            cached.sign(b"header");
            let saved = cached.save_compact();
            let (loaded, pk) = K::load_with_threads(&saved, 2);
            assert_eq!(take_calls(), vec![(2, 1), (2, 0), (2, 0)]);
            assert_eq!(pk, kpk);
            assert_eq!(loaded.save_compact().spent, 1);
            cached = loaded;
        } else {
            cached.update().unwrap();
            assert_eq!(take_calls(), vec![(2, 0)]);
        }
    }
}
