//! Slot-indexed LMS: the `slot_ots` idea with RFC 8554 machinery.
//!
//! One LMS tree of height 17 per period, leaf `q` = slot offset within the
//! period (129,600 slots), signed with stock LM-OTS (SP 800-208's approved
//! Winternitz widths) and RFC 8554's hashing, addressing and signature
//! layout. Only the height is outside the RFC (5, 10, 15, 20, 25), so the
//! tree carries a private-use typecode; a verifier that accepts that code
//! is otherwise the standard's algorithm over the standard's bytes. The
//! signature is 588 B larger than the per-period `Lms<W, 10>` leaf, the
//! seven extra path levels, and key generation is 128x heavier per period,
//! since every slot gets a one-time key whether the pool wins it or not.
//!
//! What it buys is the same as `slot_ots`: the leaf index comes from the
//! header's slot, so there is no counter to keep, only a monotonic
//! last-signed-slot guard; LMS signing is deterministic already (`C` is
//! derived), so re-signing a header reproduces the signature and only a
//! different header at the same slot is a reuse, which the guard refuses.
//! Against `slot_ots`, the trade is assurance for bytes: no grind and no
//! new encoding, at 2.7 kB instead of 1 kB.

use core::marker::PhantomData;

use crate::leaf::PeriodScheme;
use crate::lms::{Lms, LmsPk, LmsSig, LmsSk};

pub const SLOTS_PER_PERIOD: u32 = 129_600;
const H: u32 = 17;

/// `N` is the hash width: 32 (RFC 8554), 24 (RFC 9708's SHA-256/192) or
/// the experimental 16, the width `slot_ots` runs at.
/// Unchecked signing is deliberately not part of the public API:
/// ```compile_fail
/// use pq_kes::slot_lms::{SlotLms, SlotLmsSk};
/// fn bypass(sk: &SlotLmsSk<4>) {
///     SlotLms::<4>::sign_at(sk, 0, b"header");
/// }
/// ```
pub struct SlotLms<const W: u32, const N: usize = 32>(PhantomData<()>);

pub struct SlotLmsSk<const W: u32, const N: usize = 32> {
    inner: LmsSk<W, H, N>,
    /// The monotonic guard: the last slot signed in this period.
    last_slot: Option<u32>,
}

impl<const W: u32, const N: usize> SlotLms<W, N> {
    /// Internal signing primitive; callers must go through `sign_slot`.
    fn sign_at(sk: &SlotLmsSk<W, N>, slot: u32, msg: &[u8]) -> LmsSig<N> {
        assert!(
            slot < SLOTS_PER_PERIOD,
            "slot offset {slot} outside the period"
        );
        sk.inner.sign_at(slot, msg)
    }
}

impl<const W: u32, const N: usize> PeriodScheme for SlotLms<W, N> {
    type SecretKey = SlotLmsSk<W, N>;
    type PublicKey = LmsPk<N>;
    type Signature = LmsSig<N>;

    const NAME: &'static str = match N {
        32 => "slot-LMS h17",
        24 => "slot-LMS/192 h17",
        _ => "slot-LMS/128 h17",
    };

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        let (inner, pk) = Lms::<W, H, N>::keygen(seed);
        (
            SlotLmsSk {
                inner,
                last_slot: None,
            },
            pk,
        )
    }

    fn sign(_sk: &mut Self::SecretKey, _msg: &[u8]) -> Self::Signature {
        panic!("slot-LMS requires sign_slot with the header's slot offset")
    }

    fn sign_slot(sk: &mut Self::SecretKey, slot: u32, msg: &[u8]) -> Self::Signature {
        assert!(
            slot < SLOTS_PER_PERIOD,
            "slot offset {slot} outside the period"
        );
        if let Some(last) = sk.last_slot {
            assert!(slot > last, "slot {slot} already signed (last signed slot {last}): refusing to reuse a one-time key");
        }
        sk.last_slot = Some(slot);
        Self::sign_at(sk, slot, msg)
    }

    fn verify(_pk: &Self::PublicKey, _msg: &[u8], _sig: &Self::Signature) -> bool {
        // Checking the LMS signature alone would trust its caller-chosen q.
        false
    }

    fn verify_slot(pk: &Self::PublicKey, slot: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        sig.q == slot && slot < SLOTS_PER_PERIOD && Lms::<W, H, N>::verify(pk, msg, sig)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        Lms::<W, H, N>::pk_bytes(pk)
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        Lms::<W, H, N>::sig_bytes(sig)
    }
    fn keygen_at(seed: &[u8; 32], spent: u32) -> (Self::SecretKey, Self::PublicKey) {
        assert!(
            spent <= SLOTS_PER_PERIOD,
            "saved slot state outside the period"
        );
        let (mut sk, pk) = Self::keygen(seed);
        sk.last_slot = spent.checked_sub(1);
        (sk, pk)
    }

    fn spent(sk: &Self::SecretKey) -> u32 {
        sk.last_slot.map_or(0, |slot| slot + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "2^17-leaf LMS keygen, ~13 s in release"]
    fn slot_lms_roundtrip_deterministic_and_guarded() {
        let seed = [6u8; 32];
        let (mut sk, pk) = SlotLms::<4>::keygen(&seed);
        for slot in [0u32, 1, 4095, 77_777, SLOTS_PER_PERIOD - 1] {
            let sig = SlotLms::<4>::sign_at(&sk, slot, b"header");
            assert_eq!(
                SlotLms::<4>::sig_bytes(&sig).len(),
                4 + 4 + 32 + 67 * 32 + 4 + 17 * 32
            );
            assert!(SlotLms::<4>::verify_slot(&pk, slot, b"header", &sig));
            assert!(!SlotLms::<4>::verify_slot(&pk, slot, b"other", &sig));
            assert!(!SlotLms::<4>::verify_slot(&pk, slot ^ 1, b"header", &sig));
            let again = SlotLms::<4>::sign_at(&sk, slot, b"header");
            assert_eq!(
                SlotLms::<4>::sig_bytes(&again),
                SlotLms::<4>::sig_bytes(&sig)
            );
        }
        SlotLms::<4>::sign_slot(&mut sk, 10, b"a");
        let reuse = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            SlotLms::<4>::sign_slot(&mut sk, 10, b"b");
        }));
        assert!(
            reuse.is_err(),
            "the guard must refuse a second header in a slot"
        );
        assert_eq!(SlotLms::<4>::spent(&sk), 11);
    }
}
