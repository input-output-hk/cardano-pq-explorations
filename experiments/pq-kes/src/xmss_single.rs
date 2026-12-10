//! The hash-based candidate as a single tree: the period is the top bits of
//! one leaf index.
//!
//! Kept for comparison. `crate::xmss` is the shape to prefer, since this one
//! cannot make key generation conformant (see below).
//!
//! The constraint that shapes it: a pool signs every header it makes within a
//! period, so the period's signer must be many-time, while WOTS+ is strictly
//! one-time. The resolution is to give each period its own block of one-time
//! leaves rather than a single leaf.
//!
//! Concretely a tree of `2^(P+L)` leaves whose top `P` levels select the
//! period and whose bottom `L` levels index the signatures within it. The
//! deployment geometry is `P = 6`, `L = 10`: 64 periods of 1024 signatures,
//! against a saturated pool's expectation of about 13 per period.
//!
//! Forward security comes from a seed chain across periods. Period `p`'s
//! secret is `seed_p`, and `seed_{p+1} = H(seed_p, "next")`, so advancing is
//! cheap and going back is impossible. The tree itself is public and kept in
//! full; only `seed_p` is secret, and it is zeroized on every boundary.
//!
//! ## Relationship to the standard
//!
//! The WOTS+ leaves, the L-trees, the node hashing, the addressing, the
//! message randomization and the signature layout are RFC 8391's, with secret
//! keys derived per SP 800-208 §6.2. What is *not* the standard's is the
//! scheme built on top: SP 800-208 specifies a single tree with a monotone
//! index and no notion of a period, and standard XMSS is not forward secure.
//! The period gating in `verify` and the seed chain in `update` are additions.
//! So this is a bespoke KES assembled from conformant components, which is a
//! weaker claim than "standardised scheme" and worth stating plainly when
//! the candidate's standards alignment is argued.
//!
//! Two deviations remain even at the component level. The primitive is
//! Blake2b-256 unless `--features sha2` is set, where SP 800-208 approves only
//! SHA-256, SHA-512 and SHAKE. And `SK_PRF` is derived from the master seed
//! rather than drawn at random, so that key generation is deterministic from
//! one 32-byte seed; it is never erased, which costs nothing, since `r` is
//! public and knowing it forges nothing.
//!
//! Signature: 4-byte index, 32-byte randomizer, WOTS+ signature (2144 B) and
//! an auth path of 32 B per level. At `P + L = 16` that is 2692 B, matching
//! RFC 8391's `4 + n + (len + h) * n`. No leaf public key travels, because
//! WOTS+ verification recovers it.

use crate::adrs::{Adrs, TYPE_HASHTREE, TYPE_OTS};
use crate::hash::{h_msg, hash, Prf};
use crate::sum::{Error, Kes};
use crate::wots;
use zeroize::Zeroize;

/// A KES built from one XMSS instance per period.
///
/// `P` is the number of period-selecting levels and `L` the number of
/// signature-indexing levels below them, so the scheme covers `2^P` periods
/// of `2^L` signatures each.
pub struct XmssKes<const P: u32, const L: u32> {
    /// Secret for the current period. Zeroized when the period advances.
    seed: [u8; 32],
    /// Public seed and the PRF keyed by it, used to tweak every hash. Not
    /// secret.
    tw: wots::Tweaks,
    /// Key for the message randomizer, precomputed for the same reason.
    randomizer: Prf,
    /// Kept because the message digest binds it.
    root: [u8; 32],
    period: u32,
    /// Signatures already spent in this period.
    used: u32,
    /// Every node of the tree, level by level: `nodes[0]` are the leaves.
    /// Public data, so keeping it costs nothing in forward security.
    nodes: Vec<Vec<[u8; 32]>>,
}

pub use crate::xmss::XmssPk;

/// Signature: the index, the message randomizer, the one-time signature, and
/// the path proving its leaf belongs to the tree.
#[derive(Clone)]
pub struct XmssSig {
    pub index: u32,
    pub r: [u8; 32],
    pub wots: wots::WotsSig,
    pub auth: Vec<[u8; 32]>,
}

fn next_period_seed(seed: &[u8; 32]) -> [u8; 32] {
    hash(&[seed, b"next"])
}

fn leaf_seed(period_seed: &[u8; 32], leaf_in_period: u32) -> [u8; 32] {
    hash(&[period_seed, b"leaf", &leaf_in_period.to_be_bytes()])
}

/// `toByte(x, 32)`, the index encoding the RFC feeds to `PRF` and `H_msg`.
fn to_byte32(x: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[28..].copy_from_slice(&x.to_be_bytes());
    out
}

fn ots_adrs(leaf: u32) -> Adrs {
    let mut adrs = Adrs::new();
    adrs.set_type(TYPE_OTS);
    adrs.set_ots(leaf);
    adrs
}

/// `M' = H_msg(r || root || toByte(idx, n), M)` (RFC 8391 Algorithm 12).
///
/// Binding the root and the index is what makes the digest a target-collision
/// problem per key and per position. Hashing the message alone would leave the
/// scheme resting on plain collision resistance across every signature ever
/// made, which is the weaker assumption and the cheaper attack.
fn message_digest(r: &[u8; 32], root: &[u8; 32], index: u32, msg: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 96];
    key[..32].copy_from_slice(r);
    key[32..64].copy_from_slice(root);
    key[64..].copy_from_slice(&to_byte32(index));
    h_msg(&key, msg)
}

impl<const P: u32, const L: u32> XmssKes<P, L> {
    const HEIGHT: u32 = P + L;
    const LEAVES: u32 = 1 << (P + L);
    const PER_PERIOD: u32 = 1 << L;

    /// Produce the signature a given leaf of the current period would make,
    /// without consuming it.
    ///
    /// Signing splits into a pure computation and a state advance. Separating
    /// them is what lets a benchmark measure the cost of one signature: the
    /// leaves are one-time, so a loop over `sign` exhausts the period, which
    /// is the same property that rules out bare WOTS+ as a period's signer.
    ///
    /// Calling this twice with the same `leaf_in_period` reuses a one-time
    /// key and leaks the secret, which is why `sign` owns the counter and
    /// nothing outside the benchmark should reach past it.
    pub fn sign_with_leaf(&self, leaf_in_period: u32, msg: &[u8]) -> XmssSig {
        let index = self.period * Self::PER_PERIOD + leaf_in_period;
        let r = self.randomizer.eval(&to_byte32(index));
        let digest = message_digest(&r, &self.root, index, msg);
        let ls = leaf_seed(&self.seed, leaf_in_period);
        XmssSig {
            index,
            r,
            wots: wots::sign(&ls, &self.tw, &mut ots_adrs(index), &digest),
            auth: self.auth_path(index),
        }
    }

    /// Sibling hashes from the current leaf up to the root.
    fn auth_path(&self, mut index: u32) -> Vec<[u8; 32]> {
        let mut path = Vec::with_capacity(Self::HEIGHT as usize);
        for level in 0..Self::HEIGHT as usize {
            let sibling = index ^ 1;
            path.push(self.nodes[level][sibling as usize]);
            index >>= 1;
        }
        path
    }
}

impl<const P: u32, const L: u32> Kes for XmssKes<P, L> {
    type PublicKey = XmssPk;
    type Signature = XmssSig;

    const PERIODS: u32 = 1 << P;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey) {
        let pub_seed = hash(&[seed, b"public"]);
        let tw = wots::Tweaks::new(&pub_seed);
        let randomizer = Prf::new(&hash(&[seed, b"sk_prf"]));

        // Walk the period chain forward, computing every leaf. This is the
        // eager part: 2^(P+L) WOTS+ public keys, each 67 chains of 15 steps
        // and then an L-tree over the result. It is also the only part a
        // hypertree would avoid, and at this geometry it costs tens of
        // seconds once per op-cert cycle, which is why the plan does not use
        // one.
        let mut leaves = Vec::with_capacity(Self::LEAVES as usize);
        let mut period_seed = *seed;
        for _ in 0..Self::PERIODS {
            for i in 0..Self::PER_PERIOD {
                let ls = leaf_seed(&period_seed, i);
                let index = leaves.len() as u32;
                let pk = wots::public_key(&ls, &tw, &mut ots_adrs(index));
                leaves.push(wots::ltree(&pk, &tw, &mut wots::ltree_adrs(index)));
            }
            period_seed = next_period_seed(&period_seed);
        }

        let mut nodes = vec![leaves];
        let mut height = 0u32;
        while nodes.last().unwrap().len() > 1 {
            let below = nodes.last().unwrap();
            let mut level = Vec::with_capacity(below.len() / 2);
            let mut adrs = Adrs::new();
            adrs.set_type(TYPE_HASHTREE);
            adrs.set_tree_height(height);
            for (i, pair) in below.chunks(2).enumerate() {
                adrs.set_tree_index(i as u32);
                level.push(wots::rand_hash(&pair[0], &pair[1], &tw, &mut adrs));
            }
            nodes.push(level);
            height += 1;
        }
        let root = nodes.last().unwrap()[0];

        (
            XmssKes {
                seed: *seed,
                tw,
                randomizer,
                root,
                period: 0,
                used: 0,
                nodes,
            },
            XmssPk { root, pub_seed },
        )
    }

    fn sign(&mut self, msg: &[u8]) -> Self::Signature {
        assert!(
            self.used < Self::PER_PERIOD,
            "period exhausted: {} signatures already spent",
            self.used
        );
        let sig = self.sign_with_leaf(self.used, msg);
        self.used += 1;
        sig
    }

    fn update(&mut self) -> Result<(), Error> {
        if self.period + 1 >= Self::PERIODS {
            return Err(Error::Exhausted);
        }

        let next = next_period_seed(&self.seed);
        self.seed.zeroize();
        self.seed = next;
        self.period += 1;
        self.used = 0;
        Ok(())
    }

    fn period(&self) -> u32 {
        self.period
    }

    fn verify(pk: &Self::PublicKey, period: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        // The slot fixes which block of leaves may sign, which is what stops a
        // compromised key reaching back into an earlier period.
        if sig.index / Self::PER_PERIOD != period {
            return false;
        }
        if sig.auth.len() != Self::HEIGHT as usize {
            return false;
        }

        // Recover the leaf public key from the signature, compress it with the
        // L-tree, and walk the path to the root.
        let tw = wots::Tweaks::new(&pk.pub_seed);
        let digest = message_digest(&sig.r, &pk.root, sig.index, msg);
        let recovered =
            wots::public_key_from_sig(&sig.wots, &tw, &mut ots_adrs(sig.index), &digest);
        let mut node = wots::ltree(&recovered, &tw, &mut wots::ltree_adrs(sig.index));

        let mut adrs = Adrs::new();
        adrs.set_type(TYPE_HASHTREE);
        adrs.set_tree_index(sig.index);
        let mut index = sig.index;
        for (level, sibling) in sig.auth.iter().enumerate() {
            adrs.set_tree_height(level as u32);
            let parent = if index & 1 == 0 {
                adrs.tree_index() / 2
            } else {
                (adrs.tree_index() - 1) / 2
            };
            adrs.set_tree_index(parent);
            node = if index & 1 == 0 {
                wots::rand_hash(&node, sibling, &tw, &mut adrs)
            } else {
                wots::rand_hash(sibling, &node, &tw, &mut adrs)
            };
            index >>= 1;
        }

        node == pk.root
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        let mut out = pk.root.to_vec();
        out.extend_from_slice(&pk.pub_seed);
        out
    }

    /// `idx_sig || r || sig_ots || auth`, RFC 8391 §4.1.8.
    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = sig.index.to_be_bytes().to_vec();
        out.extend_from_slice(&sig.r);
        out.extend_from_slice(&wots::serialize(&sig.wots));
        for node in &sig.auth {
            out.extend_from_slice(node);
        }
        out
    }
}
