//! XMSS as the *leaf scheme* of the sum composition.
//!
//! The XMSS shape with the strongest standards claim, and the one to reach
//! for by default: each period is a standalone RFC 8391 XMSS keypair, nothing
//! composed by hand. `Sum6<Xmss<10>>` reuses the existing generic
//! composition, whose seed schedule already hands each leaf its own secret and
//! erases it at the boundary, which is exactly what SP 800-208 §6.2 wants for
//! `S` and exactly what forward security wants for erasure.
//!
//! ## What this buys over a single tree
//!
//! Key generation, and independent verifiability. A single tree covering every
//! period cannot have one `S` per key without regenerating spent leaves, so
//! `xmss_single` derives leaf secrets by a scheme the standard does not
//! describe. Here each period is its own tree with its own `S`, which is §6.2
//! verbatim.
//!
//! The digest follows from that. RFC 8391 binds the root of the tree being
//! verified, which only works if the verifier holds that root before it starts,
//! and `Sum::verify` supplies exactly that: it passes the selected child's
//! public key down as it recurses. So the digest binds the period's own root
//! and an index local to it, and the bytes below are a literal
//! `XMSS-SHA2_10_256` signature under `--features sha2` — hand them plus the
//! public key to any certified implementation and they verify.
//!
//! ## What it costs
//!
//! The public key is `(root, SEED)`, 64 bytes, because RFC 8391 requires a
//! per-keypair `SEED` and the sum composition gives a leaf no way to learn a
//! shared one — `PeriodScheme::keygen` sees a seed and nothing else. So the
//! innermost level of the composition carries 128 bytes where a hash pair
//! would carry 64, and every level carries a *pair* where a Merkle path would
//! carry one sibling. `Sum6<Xmss<10>>` comes to 2948 B against `xmss_single`'s
//! 2692:
//!
//! ```text
//!   2500 B   inner XMSS signature: 4 + 32 + 2144 + 10 * 32
//!    128 B   innermost level, two 64-byte leaf public keys
//!    320 B   five levels above, 32-byte hash pairs
//!   ------
//!   2948 B
//! ```
//!
//! That 256 B is the price of the conformance claim, and the measurements in
//! the README say it is barely a price: the authentication path is 10 levels
//! rather than 16, so this is the *faster* of the two to verify.

use crate::adrs::{Adrs, TYPE_HASHTREE, TYPE_OTS};
use crate::hash::{h_msg, hash, Prf};
use crate::leaf::PeriodScheme;
use crate::tree;
use crate::wots::{self, Tweaks};
use zeroize::Zeroize;

/// One period's signer: an XMSS tree of `2^H` one-time keys.
///
/// Many-time within the period, which is what `PeriodScheme` requires, and
/// what bare WOTS+ cannot provide.
pub struct Xmss<const H: u32>;

/// Secret state: `S` plus the public tree.
pub struct XmssSk<const H: u32> {
    /// `S` in SP 800-208 §6.2. Zeroized on drop.
    s: [u8; 32],
    tw: Tweaks,
    randomizer: Prf,
    root: [u8; 32],
    nodes: Vec<Vec<[u8; 32]>>,
    /// One-time keys already spent.
    used: u32,
}

impl<const H: u32> XmssSk<H> {
    /// Produce the signature a given one-time key would make, without spending
    /// it.
    ///
    /// Benchmarking only, and the same escape hatch the other two shapes need:
    /// a criterion loop over `sign` would exhaust the period long before it
    /// settled, and reusing a one-time key leaks the secret.
    pub fn sign_at(&self, index: u32, msg: &[u8]) -> XmssSig {
        let r = self.randomizer.eval(&to_byte32(index));
        let digest = message_digest(&r, &self.root, index, msg);
        XmssSig {
            index,
            r,
            wots: wots::sign(&self.s, &self.tw, &mut ots_adrs(index), &digest),
            auth: tree::auth_path(&self.nodes, index, H),
        }
    }
}

impl<const H: u32> Drop for XmssSk<H> {
    fn drop(&mut self) {
        self.s.zeroize();
    }
}

/// Public key: the tree root plus the public seed, as RFC 8391 §4.1.7 defines
/// it. Shared by both XMSS shapes.
///
/// RFC 8391 puts SEED in the public key because every hash in the scheme is
/// tweaked by it, and that has a consequence for Cardano: a KES verification
/// key becomes 64 bytes where `kes_vkey` in the Conway CDDL is 32. The op cert
/// format has to widen by 32 bytes, which is small but real, and lands in the
/// same restructuring PQ-PRAOS §2c already proposes.
#[derive(Clone, PartialEq)]
pub struct XmssPk {
    pub root: [u8; 32],
    pub pub_seed: [u8; 32],
}

/// An RFC 8391 XMSS signature: `idx_sig || r || sig_ots || auth`.
#[derive(Clone)]
pub struct XmssSig {
    pub index: u32,
    pub r: [u8; 32],
    pub wots: wots::WotsSig,
    pub auth: Vec<[u8; 32]>,
}

fn to_byte32(x: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[28..].copy_from_slice(&x.to_be_bytes());
    out
}

/// Layer 0, tree 0: a standalone XMSS tree, not a subtree of a hypertree.
fn ots_adrs(leaf: u32) -> Adrs {
    let mut adrs = Adrs::new();
    adrs.set_type(TYPE_OTS);
    adrs.set_ots(leaf);
    adrs
}

fn hashtree_adrs() -> Adrs {
    let mut adrs = Adrs::new();
    adrs.set_type(TYPE_HASHTREE);
    adrs
}

/// `M' = H_msg(r || root || toByte(idx, n), M)`, RFC 8391 Algorithm 12, with
/// this tree's own root and an index local to it.
fn message_digest(r: &[u8; 32], root: &[u8; 32], index: u32, msg: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 96];
    key[..32].copy_from_slice(r);
    key[32..64].copy_from_slice(root);
    key[64..].copy_from_slice(&to_byte32(index));
    h_msg(&key, msg)
}

impl<const H: u32> PeriodScheme for Xmss<H> {
    type SecretKey = XmssSk<H>;
    type PublicKey = XmssPk;
    type Signature = XmssSig;

    const NAME: &'static str = "XMSS";

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        let pub_seed = hash(&[seed, b"public"]);
        let tw = Tweaks::new(&pub_seed);
        let randomizer = Prf::new(&hash(&[seed, b"sk_prf"]));
        // `S` for this tree. The sum composition derived `seed` for this leaf
        // alone and erases its own copy at the boundary, so one secret per
        // period is exactly what §6.2 asks for.
        let s = *seed;

        let leaves = (0..1u32 << H)
            .map(|i| {
                let pk = wots::public_key(&s, &tw, &mut ots_adrs(i));
                wots::ltree(&pk, &tw, &mut wots::ltree_adrs(i))
            })
            .collect();

        let nodes = tree::build(leaves, &tw, hashtree_adrs());
        let root = tree::root(&nodes);

        (
            XmssSk {
                s,
                tw,
                randomizer,
                root,
                nodes,
                used: 0,
            },
            XmssPk { root, pub_seed },
        )
    }

    /// Takes `&mut` because each signature spends a one-time key. Ed25519 and
    /// ML-DSA do not need it; a hash-based leaf does, and that asymmetry is
    /// the only change this shape forces on the composition.
    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature {
        assert!(
            sk.used < 1 << H,
            "period exhausted: {} one-time keys already spent",
            sk.used
        );
        let index = sk.used;
        sk.used += 1;
        sk.sign_at(index, msg)
    }

    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool {
        if sig.index >= 1 << H || sig.auth.len() != H as usize {
            return false;
        }

        let tw = Tweaks::new(&pk.pub_seed);
        let digest = message_digest(&sig.r, &pk.root, sig.index, msg);
        let recovered =
            wots::public_key_from_sig(&sig.wots, &tw, &mut ots_adrs(sig.index), &digest);
        let leaf = wots::ltree(&recovered, &tw, &mut wots::ltree_adrs(sig.index));

        tree::climb(leaf, sig.index, &sig.auth, &tw, hashtree_adrs()) == pk.root
    }

    /// Restore a key mid-period: `spent` one-time keys are marked consumed,
    /// so the next signature continues the index sequence instead of reusing
    /// a spent key.
    fn keygen_at(seed: &[u8; 32], spent: u32) -> (Self::SecretKey, Self::PublicKey) {
        let (mut sk, pk) = Self::keygen(seed);
        sk.used = spent;
        (sk, pk)
    }

    fn spent(sk: &Self::SecretKey) -> u32 {
        sk.used
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        let mut out = pk.root.to_vec();
        out.extend_from_slice(&pk.pub_seed);
        out
    }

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
