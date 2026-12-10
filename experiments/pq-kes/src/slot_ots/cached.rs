//! A full height-17 slot tree with bounded public-node storage.
//! All 2^17 leaves are real, including the unused tail beyond slot 129,599.
//! Only the current period's secret is retained; the outer KES erases it.
use super::*;

/// LOWER is the cached subtree height. Thread count is a runtime keygen option.
/// This is a storage variant of `SlotXmss<false>`, with the same signatures.
pub struct CachedSlotXmss<const LOWER: u32 = 8>;

pub struct CachedSlotSk<const LOWER: u32> {
    pp: [u8; 16],
    s: [u8; 32],
    upper: Vec<Vec<Node>>,
    lower: Option<(u32, Vec<Vec<Node>>)>,
    last_slot: Option<u32>,
}

impl<const LOWER: u32> Drop for CachedSlotSk<LOWER> {
    fn drop(&mut self) {
        self.s.zeroize();
    }
}

// Upper-tree tweaks must continue at height LOWER+1 in the original tree.
fn upper_tree(pp: &[u8; 16], roots: Vec<Node>, lower: u32) -> Vec<Vec<Node>> {
    let mut levels = vec![roots];
    while levels.last().unwrap().len() > 1 {
        let height = lower + levels.len() as u32;
        let next = levels
            .last()
            .unwrap()
            .chunks_exact(2)
            .enumerate()
            .map(|(j, p)| th(pp, &enc(TW_NODE, 0, height, j as u32), &[&p[0], &p[1]]))
            .collect();
        levels.push(next);
    }
    levels
}

fn lower_tree(pp: &[u8; 16], s: &[u8; 32], lower: u32, index: u32) -> Vec<Vec<Node>> {
    let base = index << lower;
    let leaves = (base..base + (1 << lower))
        .map(|e| ots_leaf(pp, s, 0, e))
        .collect();
    build(pp, 0, leaves, base)
}

impl<const LOWER: u32> CachedSlotXmss<LOWER> {
    fn keygen_height(seed: &[u8; 32], height: u32, threads: usize) -> (CachedSlotSk<LOWER>, [u8; 32]) {
        assert!(LOWER > 0 && LOWER < height && height <= H_FLAT);
        assert!(threads > 0, "keygen threads must be positive");
        let (pp, s) = derive_params(seed);
        let s = zeroize::Zeroizing::new(s);
        let mut roots = vec![[0; N]; 1 << (height - LOWER)];
        let workers = threads.min(roots.len());
        // Each worker holds one lower subtree, then discards it. Never build
        // a full-tree vector or retain all per-period secrets for parallelism.
        if workers == 1 {
            for (i, root) in roots.iter_mut().enumerate() {
                *root = lower_tree(&pp, &s, LOWER, i as u32).last().unwrap()[0];
            }
        } else {
            let chunk = roots.len().div_ceil(workers);
            std::thread::scope(|scope| {
                for (group, slice) in roots.chunks_mut(chunk).enumerate() {
                    let pp = &pp;
                    let s = &*s;
                    scope.spawn(move || {
                        for (i, root) in slice.iter_mut().enumerate() {
                            *root = lower_tree(pp, s, LOWER, (group * chunk + i) as u32)
                                .last()
                                .unwrap()[0];
                        }
                    });
                }
            });
        }
        let upper = upper_tree(&pp, roots, LOWER);
        let mut pk = [0; 32];
        pk[..16].copy_from_slice(&upper.last().unwrap()[0]);
        pk[16..].copy_from_slice(&pp);
        (
            CachedSlotSk {
                pp,
                s: *s,
                upper,
                lower: None,
                last_slot: None,
            },
            pk,
        )
    }

    /// Replace the sole lower cache without consuming a slot. The caller can
    /// prepare an upcoming winning slot; signing also calls this lazily.
    pub fn prepare(sk: &mut CachedSlotSk<LOWER>, slot: u32) {
        assert!(slot < SLOTS_PER_PERIOD, "slot outside the period");
        let index = slot >> LOWER;
        if sk.lower.as_ref().map(|v| v.0) != Some(index) {
            // Drop first so replacement does not transiently retain two caches.
            sk.lower = None;
            let levels = lower_tree(&sk.pp, &sk.s, LOWER, index);
            assert_eq!(levels.last().unwrap()[0], sk.upper[0][index as usize]);
            sk.lower = Some((index, levels));
        }
    }

    /// Public Merkle-node payload only (excludes Vec headers and allocator).
    pub fn node_bytes(sk: &CachedSlotSk<LOWER>) -> usize {
        let upper: usize = sk.upper.iter().map(Vec::len).sum();
        let lower: usize = sk
            .lower
            .as_ref()
            .map_or(0, |v| v.1.iter().map(Vec::len).sum());
        (upper + lower) * N
    }
}

impl<const LOWER: u32> PeriodScheme for CachedSlotXmss<LOWER> {
    type SecretKey = CachedSlotSk<LOWER>;
    type PublicKey = [u8; 32];
    type Signature = SlotSig;
    const NAME: &'static str = "slot-XMSS one-tree cached";

    fn keygen(seed: &[u8; 32]) -> (CachedSlotSk<LOWER>, [u8; 32]) {
        Self::keygen_with_threads(seed, 1)
    }
    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (CachedSlotSk<LOWER>, [u8; 32]) {
        Self::keygen_height(seed, H_FLAT, threads)
    }
    fn keygen_at(seed: &[u8; 32], spent: u32) -> (CachedSlotSk<LOWER>, [u8; 32]) {
        Self::keygen_at_with_threads(seed, spent, 1)
    }
    fn keygen_at_with_threads(
        seed: &[u8; 32], spent: u32, threads: usize,
    ) -> (CachedSlotSk<LOWER>, [u8; 32]) {
        assert!(
            spent <= SLOTS_PER_PERIOD,
            "saved slot state outside the period"
        );
        let (mut sk, pk) = Self::keygen_with_threads(seed, threads);
        sk.last_slot = spent.checked_sub(1);
        (sk, pk)
    }
    fn spent(sk: &CachedSlotSk<LOWER>) -> u32 {
        sk.last_slot.map_or(0, |s| s + 1)
    }
    fn prepare_slot(sk: &mut CachedSlotSk<LOWER>, slot: u32) {
        Self::prepare(sk, slot);
    }
    fn sign(_: &mut CachedSlotSk<LOWER>, _: &[u8]) -> SlotSig {
        panic!("slot-XMSS requires sign_slot with the header's slot offset")
    }
    fn sign_slot(sk: &mut CachedSlotSk<LOWER>, slot: u32, msg: &[u8]) -> SlotSig {
        assert!(slot < SLOTS_PER_PERIOD, "slot outside the period");
        assert!(
            sk.last_slot.is_none_or(|last| slot > last),
            "slot already spent"
        );
        sk.last_slot = Some(slot);
        Self::prepare(sk, slot);
        let ots = ots_sign(&sk.pp, &sk.s, 0, slot, msg);
        let mut auth = auth_path(&sk.lower.as_ref().unwrap().1, slot & ((1 << LOWER) - 1));
        auth.extend(auth_path(&sk.upper, slot >> LOWER));
        SlotSig {
            slot,
            rho: ots.rho,
            chains: ots.chains,
            auth,
            top: None,
        }
    }
    fn verify(pk: &[u8; 32], msg: &[u8], sig: &SlotSig) -> bool {
        SlotXmss::<false>::verify(pk, msg, sig)
    }
    fn verify_slot(pk: &[u8; 32], slot: u32, msg: &[u8], sig: &SlotSig) -> bool {
        SlotXmss::<false>::verify_slot(pk, slot, msg, sig)
    }
    fn pk_bytes(pk: &[u8; 32]) -> Vec<u8> {
        pk.to_vec()
    }
    fn sig_bytes(sig: &SlotSig) -> Vec<u8> {
        SlotXmss::<false>::sig_bytes(sig)
    }
}

/// Public nodes only. Private fields prevent constructing an unchecked
/// cache; this type has no seed, chain secret or signing progress.
pub struct SlotUpperCache<const LOWER: u32> {
    pp: [u8; 16],
    upper: Vec<Vec<Node>>,
}

impl<const LOWER: u32> crate::leaf::PublicCacheScheme
    for CachedSlotXmss<LOWER>
{
    type PublicCache = SlotUpperCache<LOWER>;

    fn into_public_cache(mut sk: Self::SecretKey) -> Self::PublicCache {
        SlotUpperCache {
            pp: sk.pp,
            upper: std::mem::take(&mut sk.upper),
        }
        // Dropping sk zeroizes its secret and discards any lower subtree.
    }

    fn keygen_from_public_cache(
        seed: &[u8; 32],
        spent: u32,
        cache: Self::PublicCache,
    ) -> (Self::SecretKey, Self::PublicKey) {
        assert!(
            spent <= SLOTS_PER_PERIOD,
            "saved slot state outside the period"
        );
        let (pp, s) = derive_params(seed);
        let s = zeroize::Zeroizing::new(s);
        assert_eq!(pp, cache.pp, "public cache belongs to another period seed");
        let mut pk = [0; 32];
        pk[..16].copy_from_slice(&cache.upper.last().unwrap()[0]);
        pk[16..].copy_from_slice(&pp);
        (
            CachedSlotSk {
                pp,
                s: *s,
                upper: cache.upper,
                lower: None,
                last_slot: spent.checked_sub(1),
            },
            pk,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn equivalence<const L: u32>(height: u32, threads: usize) {
        let seed = [53; 32];
        let (pp, mut s) = derive_params(&seed);
        let full = build(
            &pp,
            0,
            (0..1 << height).map(|e| ots_leaf(&pp, &s, 0, e)).collect(),
            0,
        );
        let (mut cached, pk) = CachedSlotXmss::<L>::keygen_height(&seed, height, threads);
        assert_eq!(&pk[..16], &full.last().unwrap()[0]);
        for slot in 0..1 << height {
            CachedSlotXmss::<L>::prepare(&mut cached, slot);
            let mut path = auth_path(&cached.lower.as_ref().unwrap().1, slot & ((1 << L) - 1));
            path.extend(auth_path(&cached.upper, slot >> L));
            assert_eq!(path, auth_path(&full, slot), "slot {slot}");
        }
        s.zeroize();
    }
    #[test]
    fn every_path_matches_full_tree_across_splits_and_workers() {
        equivalence::<1>(6, 1);
        equivalence::<3>(6, 3); // uneven work partition
        equivalence::<5>(6, 8); // more workers than subtrees
    }
}
