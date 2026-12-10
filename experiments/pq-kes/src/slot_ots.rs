//! Slot-indexed one-time keys as the per-period leaf.
//!
//! The counter that makes `lms`/`xmss` many-time within a period is signer
//! state that must never be lost or rewound. This leaf replaces it with the
//! slot: each period holds a Merkle tree of one-time keys, leaf `e` signs the
//! header of slot offset `e` (129,600 slots per period, so a tree of height
//! 17), and the verifier derives the leaf from the header's slot exactly as
//! it derives the period today. What remains of signer state is a monotonic
//! "last slot signed" guard: signing the same slot twice with different
//! headers is equivocation, and here it also leaks that slot's one-time key,
//! so the guard refuses it. A key reused that way forges only that slot,
//! since every other leaf is a fresh key that the slot selects, which is a
//! narrower failure than the period-wide exposure a reused counter index has.
//!
//! The one-time scheme is the target-sum WOTS+C encoding of [DKKW25] as
//! specified in the leanEthereum XMSS note: 16-byte hash values, chains of
//! 2^3 - 1 = 7 steps, v = 42 chains whose digits must sum to T = 195, so the
//! checksum chains disappear and the verifier checks the sum; a message
//! whose digest does not encode is retried under a fresh randomizer ρ, about
//! 2^15 attempts on average. The hash is SHA-256 truncated to 16 bytes with
//! the note's 16-byte tweaks (our instantiation; the note leaves H to
//! leanVM). Signing is made deterministic, ρ being a PRF of the secret, the
//! slot and the message, so that re-signing the same header reproduces the
//! same signature and only a *different* header at the same slot is a reuse.
//!
//! Two shapes: `SlotXmss<false>` is one tree of 2^17 leaves per period
//! (968 B leaf signature, ~44M hashes per period keygen); `SlotXmss<true>`
//! is a hypertree of 2^7 top leaves certifying 2^10-leaf subtrees built on
//! first use (1,664 B, ~43K hashes per period keygen, ~345K on entering a new
//! 1,024-slot window). The top-layer key at leaf τ signs the same subtree
//! root every time, deterministically, so it stays one key, one message.
//!
//! Wire layout of the leaf signature: ρ (24 B) ‖ 42 chain values (16 B each)
//! ‖ authentication path (16 B per level); for the hypertree, the bottom
//! layer's triple then the top layer's. The slot itself is not carried: it
//! is external context, as the period is.

pub mod cached;

use core::marker::PhantomData;

use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::leaf::PeriodScheme;

const N: usize = 16;
const CHAIN_LEN: u32 = 7;
const V: usize = 42;
const T: u32 = 195;
const RHO_LEN: usize = 24;
/// Mainnet's slotsPerKESPeriod.
pub const SLOTS_PER_PERIOD: u32 = 129_600;
const A_MAX: u32 = 1 << 23;

const H_FLAT: u32 = 17;

type Node = [u8; N];

/// 16-byte tweak: type ‖ layer ‖ LE32(p) ‖ LE32(j) ‖ 0^6.
fn enc(t: u8, lay: u8, p: u32, j: u32) -> [u8; 16] {
    let mut tw = [0u8; 16];
    tw[0] = t;
    tw[1] = lay;
    tw[2..6].copy_from_slice(&p.to_le_bytes());
    tw[6..10].copy_from_slice(&j.to_le_bytes());
    tw
}

/// Th(P, tw, M) = Truncate_128(SHA-256(tw ‖ P ‖ M)).
fn th(pp: &[u8; 16], tw: &[u8; 16], parts: &[&[u8]]) -> Node {
    let mut h = Sha256::new();
    h.update(tw);
    h.update(pp);
    for p in parts {
        h.update(p);
    }
    let mut out = [0u8; N];
    out.copy_from_slice(&h.finalize()[..N]);
    out
}

// Tweak types.
const TW_CHAIN: u8 = 0;
const TW_LEAF: u8 = 1;
const TW_NODE: u8 = 2;
const TW_ENC: u8 = 3;
const TW_PRF: u8 = 4;
const TW_RHO: u8 = 5;

fn chain_sk(pp: &[u8; 16], s: &[u8; 32], lay: u8, ep: u32, i: u32) -> Node {
    th(pp, &enc(TW_PRF, lay, i, ep), &[s])
}

/// Walk chain `i` of key `(lay, ep)` from position `start` for `steps` steps.
fn chain(pp: &[u8; 16], lay: u8, ep: u32, i: u32, start: u32, steps: u32, mut x: Node) -> Node {
    for k in start + 1..=start + steps {
        x = th(pp, &enc(TW_CHAIN, lay, 8 * i + k - 1, ep), &[&x]);
    }
    x
}

fn leaf_of(pp: &[u8; 16], lay: u8, ep: u32, pks: &[Node]) -> Node {
    let mut cat = Vec::with_capacity(V * N);
    for pk in pks {
        cat.extend_from_slice(pk);
    }
    th(pp, &enc(TW_LEAF, lay, 0, ep), &[&cat])
}

/// The one-time public key's leaf for key `(lay, ep)`: 42 PRF calls, 294
/// chain steps and one leaf hash.
fn ots_leaf(pp: &[u8; 16], s: &[u8; 32], lay: u8, ep: u32) -> Node {
    let pks: Vec<Node> = (0..V as u32)
        .map(|i| chain(pp, lay, ep, i, 0, CHAIN_LEN, chain_sk(pp, s, lay, ep, i)))
        .collect();
    leaf_of(pp, lay, ep, &pks)
}

/// The target-sum encoding: 42 three-bit digits summing to T, read off a
/// 128-bit digest whose two padding bits must be zero.
fn encode(pp: &[u8; 16], lay: u8, ep: u32, m: &[u8], rho: &[u8; RHO_LEN]) -> Option<[u8; V]> {
    let d = th(pp, &enc(TW_ENC, lay, 0, ep), &[m, rho, &[0u8; 8]]);
    let d0 = u64::from_le_bytes(d[..8].try_into().unwrap());
    let d1 = u64::from_le_bytes(d[8..].try_into().unwrap());
    if d0 >> 63 != 0 || d1 >> 63 != 0 {
        return None;
    }
    let mut x = [0u8; V];
    let mut sum = 0u32;
    for r in 0..V / 2 {
        x[r] = ((d0 >> (3 * r)) & 7) as u8;
        x[V / 2 + r] = ((d1 >> (3 * r)) & 7) as u8;
        sum += x[r] as u32 + x[V / 2 + r] as u32;
    }
    (sum == T).then_some(x)
}

/// Deterministic randomizer: a PRF of the secret, the position, the message
/// and the attempt number, so the same header at the same slot re-signs
/// identically.
fn rho_for(pp: &[u8; 16], s: &[u8; 32], lay: u8, ep: u32, m: &[u8], attempt: u32) -> [u8; RHO_LEN] {
    let mut h = Sha256::new();
    h.update(enc(TW_RHO, lay, attempt, ep));
    h.update(pp);
    h.update(s);
    h.update(m);
    let mut out = [0u8; RHO_LEN];
    out.copy_from_slice(&h.finalize()[..RHO_LEN]);
    out
}

#[derive(Clone)]
struct OtsSig {
    rho: [u8; RHO_LEN],
    chains: Vec<Node>,
}

fn ots_sign(pp: &[u8; 16], s: &[u8; 32], lay: u8, ep: u32, m: &[u8]) -> OtsSig {
    for attempt in 0..A_MAX {
        let rho = rho_for(pp, s, lay, ep, m, attempt);
        if let Some(x) = encode(pp, lay, ep, m, &rho) {
            let chains = (0..V as u32)
                .map(|i| {
                    chain(
                        pp,
                        lay,
                        ep,
                        i,
                        0,
                        x[i as usize] as u32,
                        chain_sk(pp, s, lay, ep, i),
                    )
                })
                .collect();
            return OtsSig { rho, chains };
        }
    }
    unreachable!("2^23 encoding attempts all failed: probability below 2^-256")
}

fn ots_leaf_from_sig(pp: &[u8; 16], lay: u8, ep: u32, m: &[u8], sig: &OtsSig) -> Option<Node> {
    let x = encode(pp, lay, ep, m, &sig.rho)?;
    if sig.chains.len() != V {
        return None;
    }
    let pks: Vec<Node> = (0..V)
        .map(|i| {
            chain(
                pp,
                lay,
                ep,
                i as u32,
                x[i] as u32,
                CHAIN_LEN - x[i] as u32,
                sig.chains[i],
            )
        })
        .collect();
    Some(leaf_of(pp, lay, ep, &pks))
}

// ---- Merkle trees (all levels kept; node tweaks use global indices) ----

/// Levels bottom-up; `base` is the global index of leaf 0 within the layer.
fn build(pp: &[u8; 16], lay: u8, leaves: Vec<Node>, base: u32) -> Vec<Vec<Node>> {
    let mut levels = vec![leaves];
    let mut lvl = 0u32;
    while levels.last().unwrap().len() > 1 {
        let below = levels.last().unwrap();
        lvl += 1;
        let up: Vec<Node> = below
            .chunks(2)
            .enumerate()
            .map(|(j, pair)| {
                let mut cat = [0u8; 2 * N];
                cat[..N].copy_from_slice(&pair[0]);
                cat[N..].copy_from_slice(&pair[1]);
                th(
                    pp,
                    &enc(TW_NODE, lay, lvl, (base >> lvl) + j as u32),
                    &[&cat],
                )
            })
            .collect();
        levels.push(up);
    }
    levels
}

fn auth_path(levels: &[Vec<Node>], mut index: u32) -> Vec<Node> {
    let height = levels.len() - 1;
    let mut path = Vec::with_capacity(height);
    for level in levels.iter().take(height) {
        path.push(level[(index ^ 1) as usize]);
        index >>= 1;
    }
    path
}

/// Fold a leaf up its authentication path; `index` is the leaf's global
/// index within the layer.
fn climb(pp: &[u8; 16], lay: u8, mut node: Node, mut index: u32, path: &[Node]) -> Node {
    for (i, sib) in path.iter().enumerate() {
        let lvl = i as u32 + 1;
        let mut cat = [0u8; 2 * N];
        if index & 1 == 0 {
            cat[..N].copy_from_slice(&node);
            cat[N..].copy_from_slice(sib);
        } else {
            cat[..N].copy_from_slice(sib);
            cat[N..].copy_from_slice(&node);
        }
        index >>= 1;
        node = th(pp, &enc(TW_NODE, lay, lvl, index), &[&cat]);
    }
    node
}

// ---- The leaf scheme ----

/// `TWO = false`: one 2^17-leaf tree per period (`TOP` ignored).
/// `TWO = true`: a top tree of height `TOP` over subtrees of height
/// `17 - TOP` built on first use. The split moves work between the period
/// boundary (top tree, 2^TOP leaves) and the first signature in each
/// window (subtree, 2^(17-TOP) leaves) without changing signature size.
/// Unchecked signing is deliberately not part of the public API:
/// ```compile_fail
/// use pq_kes::slot_ots::{SlotSk, SlotXmss};
/// fn bypass(sk: &mut SlotSk) {
///     SlotXmss::<true, 10>::sign_at(sk, 0, b"header");
/// }
/// ```
pub struct SlotXmss<const TWO: bool, const TOP: u32 = 7>(PhantomData<()>);

pub struct SlotSk {
    pp: [u8; 16],
    s: [u8; 32],
    /// Flat: the whole tree. Two-layer: the top tree.
    levels: Vec<Vec<Node>>,
    /// Two-tree only: subtrees by index, built on first use, each with the
    /// top layer's signature on its root (a deterministic grind on a fixed
    /// message, so computed once per window rather than per signature).
    subtrees: Vec<Option<(Vec<Vec<Node>>, OtsSig)>>,
    /// The monotonic guard: the last slot signed in this period.
    last_slot: Option<u32>,
}

impl Drop for SlotSk {
    fn drop(&mut self) {
        self.s.zeroize();
    }
}

#[derive(Clone)]
pub struct SlotSig {
    /// Not serialized: external context, like the period.
    pub slot: u32,
    rho: [u8; RHO_LEN],
    chains: Vec<Node>,
    auth: Vec<Node>,
    /// Two-layer only: the top layer's signature on the subtree root.
    top: Option<(([u8; RHO_LEN], Vec<Node>), Vec<Node>)>,
}

fn derive_params(seed: &[u8; 32]) -> ([u8; 16], [u8; 32]) {
    let mut pp = [0u8; 16];
    pp.copy_from_slice(
        &Sha256::new()
            .chain_update(seed)
            .chain_update(b"slot.pp")
            .finalize()[..16],
    );
    let mut s = [0u8; 32];
    s.copy_from_slice(
        &Sha256::new()
            .chain_update(seed)
            .chain_update(b"slot.s")
            .finalize(),
    );
    (pp, s)
}

impl<const TWO: bool, const TOP: u32> SlotXmss<TWO, TOP> {
    const H_BOT: u32 = H_FLAT - TOP;

    fn subtree(sk: &mut SlotSk, tau: u32) -> &(Vec<Vec<Node>>, OtsSig) {
        if sk.subtrees[tau as usize].is_none() {
            let base = tau << Self::H_BOT;
            let leaves: Vec<Node> = (0..1u32 << Self::H_BOT)
                .map(|e| ots_leaf(&sk.pp, &sk.s, 0, base + e))
                .collect();
            let levels = build(&sk.pp, 0, leaves, base);
            let root = levels.last().unwrap()[0];
            let top = ots_sign(&sk.pp, &sk.s, 1, tau, &root);
            sk.subtrees[tau as usize] = Some((levels, top));
        }
        sk.subtrees[tau as usize].as_ref().unwrap()
    }

    /// The window step of key evolution: build the subtree for `slot`'s
    /// window ahead of signing (2^H_BOT one-time public keys, their Merkle
    /// tree and the top layer's signature on its root). `sign_at` does the
    /// same work lazily if it was skipped. One-tree keys have nothing to
    /// prepare.
    pub fn prepare(sk: &mut SlotSk, slot: u32) {
        assert!(slot < SLOTS_PER_PERIOD, "slot offset {slot} outside the period");
        if TWO {
            Self::subtree(sk, slot >> Self::H_BOT);
        }
    }

    /// Internal signing primitive; callers must go through `sign_slot`.
    fn sign_at(sk: &mut SlotSk, slot: u32, msg: &[u8]) -> SlotSig {
        assert!(
            slot < SLOTS_PER_PERIOD,
            "slot offset {slot} outside the period"
        );
        if !TWO {
            let ots = ots_sign(&sk.pp, &sk.s, 0, slot, msg);
            let auth = auth_path(&sk.levels, slot);
            SlotSig {
                slot,
                rho: ots.rho,
                chains: ots.chains,
                auth,
                top: None,
            }
        } else {
            let tau = slot >> Self::H_BOT;
            let e = slot & ((1 << Self::H_BOT) - 1);
            let pp = sk.pp;
            let s = sk.s;
            let (auth, top) = {
                let (levels, top) = Self::subtree(sk, tau);
                (auth_path(levels, e), top.clone())
            };
            let bot = ots_sign(&pp, &s, 0, slot, msg);
            let top_auth = auth_path(&sk.levels, tau);
            SlotSig {
                slot,
                rho: bot.rho,
                chains: bot.chains,
                auth,
                top: Some(((top.rho, top.chains), top_auth)),
            }
        }
    }
}

impl<const TWO: bool, const TOP: u32> PeriodScheme for SlotXmss<TWO, TOP> {
    type SecretKey = SlotSk;
    type PublicKey = [u8; 32];
    type Signature = SlotSig;

    const NAME: &'static str = if TWO {
        "slot-XMSS two-tree"
    } else {
        "slot-XMSS one-tree"
    };

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        Self::keygen_with_threads(seed, 1)
    }

    fn keygen_with_threads(seed: &[u8; 32], threads: usize) -> (Self::SecretKey, Self::PublicKey) {
        assert!(threads > 0, "keygen threads must be positive");
        let (pp, s) = derive_params(seed);
        let s = zeroize::Zeroizing::new(s);
        let (levels, subtrees) = if !TWO {
            let mut leaves = vec![[0; N]; 1 << H_FLAT];
            let workers = threads.min(leaves.len());
            if workers == 1 {
                for (e, leaf) in leaves.iter_mut().enumerate() {
                    *leaf = ots_leaf(&pp, &s, 0, e as u32);
                }
            } else {
                // Parallelize only public leaf generation within this period.
                // Workers borrow the secret; global leaf addresses stay fixed.
                let chunk = leaves.len().div_ceil(workers);
                std::thread::scope(|scope| {
                    for (group, slice) in leaves.chunks_mut(chunk).enumerate() {
                        let pp = &pp;
                        let s = &*s;
                        scope.spawn(move || {
                            for (i, leaf) in slice.iter_mut().enumerate() {
                                *leaf = ots_leaf(pp, s, 0, (group * chunk + i) as u32);
                            }
                        });
                    }
                });
            }
            (build(&pp, 0, leaves, 0), Vec::new())
        } else {
            let leaves: Vec<Node> = (0..1u32 << TOP).map(|t| ots_leaf(&pp, &s, 1, t)).collect();
            (build(&pp, 1, leaves, 0), vec![None; 1 << TOP])
        };
        let root = levels.last().unwrap()[0];
        let mut pk = [0u8; 32];
        pk[..16].copy_from_slice(&root);
        pk[16..].copy_from_slice(&pp);
        (
            SlotSk {
                pp,
                s: *s,
                levels,
                subtrees,
                last_slot: None,
            },
            pk,
        )
    }

    fn prepare_slot(sk: &mut Self::SecretKey, slot: u32) {
        Self::prepare(sk, slot);
    }

    fn sign(_sk: &mut Self::SecretKey, _msg: &[u8]) -> Self::Signature {
        panic!("slot-XMSS requires sign_slot with the header's slot offset")
    }

    fn sign_slot(sk: &mut Self::SecretKey, slot: u32, msg: &[u8]) -> Self::Signature {
        assert!(
            slot < SLOTS_PER_PERIOD,
            "slot offset {slot} outside the period"
        );
        if let Some(last) = sk.last_slot {
            assert!(slot > last, "slot {slot} already signed (last signed slot {last}): refusing to reuse a one-time key");
        }
        // Reserve before computing the signature, including on failure.
        sk.last_slot = Some(slot);
        Self::sign_at(sk, slot, msg)
    }

    fn verify(_pk: &Self::PublicKey, _msg: &[u8], _sig: &Self::Signature) -> bool {
        // The signature's metadata is not trusted slot context.
        false
    }

    fn verify_slot(pk: &Self::PublicKey, slot: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        if slot >= SLOTS_PER_PERIOD || sig.slot != slot {
            return false;
        }
        let mut pp = [0u8; 16];
        pp.copy_from_slice(&pk[16..]);
        let root = &pk[..16];
        let bot = OtsSig {
            rho: sig.rho,
            chains: sig.chains.clone(),
        };
        let Some(leaf) = ots_leaf_from_sig(&pp, 0, slot, msg, &bot) else {
            return false;
        };
        if !TWO {
            sig.top.is_none()
                && sig.auth.len() == H_FLAT as usize
                && climb(&pp, 0, leaf, slot, &sig.auth) == root
        } else {
            let Some(((trho, tchains), tauth)) = &sig.top else {
                return false;
            };
            if sig.auth.len() != Self::H_BOT as usize || tauth.len() != TOP as usize {
                return false;
            }
            let tau = slot >> Self::H_BOT;
            let sub_root = climb(&pp, 0, leaf, slot, &sig.auth);
            let top = OtsSig {
                rho: *trho,
                chains: tchains.clone(),
            };
            let Some(top_leaf) = ots_leaf_from_sig(&pp, 1, tau, &sub_root, &top) else {
                return false;
            };
            climb(&pp, 1, top_leaf, tau, tauth) == root
        }
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = sig.rho.to_vec();
        for c in &sig.chains {
            out.extend_from_slice(c);
        }
        for a in &sig.auth {
            out.extend_from_slice(a);
        }
        if let Some(((rho, chains), auth)) = &sig.top {
            out.extend_from_slice(rho);
            for c in chains {
                out.extend_from_slice(c);
            }
            for a in auth {
                out.extend_from_slice(a);
            }
        }
        out
    }
    fn keygen_at(seed: &[u8; 32], spent: u32) -> (Self::SecretKey, Self::PublicKey) {
        Self::keygen_at_with_threads(seed, spent, 1)
    }

    fn keygen_at_with_threads(
        seed: &[u8; 32],
        spent: u32,
        threads: usize,
    ) -> (Self::SecretKey, Self::PublicKey) {
        assert!(
            spent <= SLOTS_PER_PERIOD,
            "saved slot state outside the period"
        );
        let (mut sk, pk) = Self::keygen_with_threads(seed, threads);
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

    fn roundtrip<const TWO: bool, const TOP: u32>(expected_len: usize) {
        let seed = [5u8; 32];
        type S<const TWO: bool, const TOP: u32> = SlotXmss<TWO, TOP>;
        let (mut sk, pk) = S::<TWO, TOP>::keygen(&seed);
        for slot in [0u32, 1, 1023, 1024, 77_777, SLOTS_PER_PERIOD - 1] {
            let sig = S::<TWO, TOP>::sign_slot(&mut sk, slot, b"header");
            assert_eq!(S::<TWO, TOP>::sig_bytes(&sig).len(), expected_len);
            assert!(S::<TWO, TOP>::verify_slot(&pk, slot, b"header", &sig));
            assert!(!S::<TWO, TOP>::verify_slot(&pk, slot, b"other", &sig));
            assert!(!S::<TWO, TOP>::verify_slot(&pk, slot ^ 1, b"header", &sig));
            // Deterministic: the same header at the same slot re-signs identically.
            let again = S::<TWO, TOP>::sign_at(&mut sk, slot, b"header");
            assert_eq!(
                S::<TWO, TOP>::sig_bytes(&again),
                S::<TWO, TOP>::sig_bytes(&sig)
            );
        }
        // A regenerated key is the same key.
        let (mut sk2, pk2) = S::<TWO, TOP>::keygen_at(&seed, 9);
        assert_eq!(pk, pk2);
        let a = S::<TWO, TOP>::sign_at(&mut sk, 500, b"h");
        let b = S::<TWO, TOP>::sign_at(&mut sk2, 500, b"h");
        assert_eq!(S::<TWO, TOP>::sig_bytes(&a), S::<TWO, TOP>::sig_bytes(&b));
    }

    #[test]
    #[ignore = "2^17-leaf keygen, ~4 s in release"]
    fn flat_roundtrip() {
        roundtrip::<false, 7>(24 + V * N + H_FLAT as usize * N);
    }

    #[test]
    fn two_tree_roundtrip_7_10() {
        roundtrip::<true, 7>(2 * (24 + V * N) + 17 * N);
    }

    #[test]
    fn two_tree_roundtrip_10_7() {
        roundtrip::<true, 10>(2 * (24 + V * N) + 17 * N);
    }

    #[test]
    fn two_tree_roundtrip_12_5() {
        roundtrip::<true, 12>(2 * (24 + V * N) + 17 * N);
    }

    #[test]
    fn encoding_is_incomparable_and_rare() {
        let (pp, s) = derive_params(&[1u8; 32]);
        let mut hits = 0u32;
        let trials = 200_000u32;
        for a in 0..trials {
            let rho = rho_for(&pp, &s, 0, 3, b"m", a);
            if let Some(x) = encode(&pp, 0, 3, b"m", &rho) {
                hits += 1;
                assert_eq!(x.iter().map(|&d| d as u32).sum::<u32>(), T);
                assert!(x.iter().all(|&d| d < 8));
            }
        }
        // Acceptance ~2^-14.85: expect ~6.8 hits in 200k; allow a wide band.
        assert!(
            (1..=25).contains(&hits),
            "unexpected acceptance count {hits}"
        );
    }

    #[test]
    #[should_panic(expected = "already signed")]
    fn guard_refuses_slot_reuse() {
        let (mut sk, _) = SlotXmss::<true, 7>::keygen(&[2u8; 32]);
        SlotXmss::<true, 7>::sign_slot(&mut sk, 10, b"a");
        SlotXmss::<true, 7>::sign_slot(&mut sk, 10, b"b");
    }
}
