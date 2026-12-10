//! Merkle tree over one-period keys: formerly a PQ-PRAOS §2b candidate,
//! since subsumed by the compact composition over committed leaves, and kept
//! as the construction the subsumption argument is measured against.
//!
//! One keypair per period, each leaf the hash of its public key, all leaves
//! committed in a single Merkle tree whose root is the KES public key. The
//! slot names the period, the period names the leaf, and a signature carries
//! the period's public key, its signature, and the path proving that public
//! key sits at that leaf.
//!
//! The comparison with the plain sum composition is the point. The sum composition also
//! commits to its leaves by hashing, but pairwise, so a signature carries both
//! children at every level and the innermost pair is two full public keys.
//! Hashing each public key before the tree is built keeps every sibling at 32
//! bytes and puts only one public key on the wire. Over ML-DSA-44 that is
//! 2420 + 1312 + 6 x 32 = 3924 B against the sum composition's 5364, and the
//! ~1.4 KB gap is exactly the second copy of a 1312-byte public key that the
//! sum's innermost level carries.
//!
//! The cost is that the leaf public key has to travel at all, because ML-DSA
//! verification takes it as an input. The hash-based candidate avoids even
//! that, since
//! WOTS+ verification recovers the public key from the signature.
//!
//! Forward security works as in `xmss`: a seed chain across periods, with the
//! period's key derived from the current link and the old link zeroized on
//! advancing. The tree is public and kept in full, so authentication paths
//! cost nothing to produce.

use crate::hash::hash;
use crate::leaf::{hash_pair, PeriodScheme};
use crate::sum::{Error, Kes};
use zeroize::Zeroize;

/// A KES built as a Merkle tree over `2^H` one-period keys.
pub struct MerkleKes<S: PeriodScheme, const H: u32> {
    /// Current link of the period chain. Zeroized when the period advances.
    seed: [u8; 32],
    sk: S::SecretKey,
    /// The current period's public key, which travels in every signature.
    vk: S::PublicKey,
    period: u32,
    /// Every node of the tree, level by level: `nodes[0]` are the leaves.
    /// Public data, so keeping it costs nothing in forward security.
    nodes: Vec<Vec<[u8; 32]>>,
}

/// Signature: the period's own signature, its public key, and the path
/// binding that public key to the committed root.
pub struct MerkleSig<S: PeriodScheme> {
    pub inner: S::Signature,
    pub vk: S::PublicKey,
    pub auth: Vec<[u8; 32]>,
}

// As in `SumSig`: a derived `Clone` would demand `S: Clone`, which is a bound
// on the scheme rather than on the values actually being cloned.
impl<S: PeriodScheme> Clone for MerkleSig<S> {
    fn clone(&self) -> Self {
        MerkleSig {
            inner: self.inner.clone(),
            vk: self.vk.clone(),
            auth: self.auth.clone(),
        }
    }
}

fn next_period_seed(seed: &[u8; 32]) -> [u8; 32] {
    hash(&[seed, b"next"])
}

/// The seed a period's keypair is generated from.
///
/// Separated from the chain link so that the signing key and the ability to
/// advance the chain are not the same secret.
fn key_seed(period_seed: &[u8; 32]) -> [u8; 32] {
    hash(&[period_seed, b"key"])
}

/// A leaf: the hash of a period's public key.
///
/// Tagged, so that a leaf can never be read as an internal node. Without the
/// tag a public key hashing to something of the shape `hash_pair(l, r)` would
/// be ambiguous, which is the standard second-preimage trap in Merkle trees.
fn leaf_node<S: PeriodScheme>(vk: &S::PublicKey) -> [u8; 32] {
    hash(&[b"leaf", &S::pk_bytes(vk)])
}

impl<S: PeriodScheme, const H: u32> MerkleKes<S, H> {
    /// Sibling hashes from the current leaf up to the root.
    fn auth_path(&self, mut index: u32) -> Vec<[u8; 32]> {
        let mut path = Vec::with_capacity(H as usize);
        for level in 0..H as usize {
            path.push(self.nodes[level][(index ^ 1) as usize]);
            index >>= 1;
        }
        path
    }
}

impl<S: PeriodScheme, const H: u32> Kes for MerkleKes<S, H> {
    type PublicKey = [u8; 32];
    type Signature = MerkleSig<S>;

    const PERIODS: u32 = 1 << H;

    fn keygen(seed: &[u8; 32]) -> (Self, Self::PublicKey) {
        // Walk the chain once, generating every period's keypair to learn its
        // public key. Only period 0's secret key is kept; the rest are
        // regenerated from their chain link when their period arrives.
        let mut leaves = Vec::with_capacity(Self::PERIODS as usize);
        let mut period_seed = *seed;
        let mut first = None;

        for p in 0..Self::PERIODS {
            let (sk, vk) = S::keygen(&key_seed(&period_seed));
            leaves.push(leaf_node::<S>(&vk));
            if p == 0 {
                first = Some((sk, vk));
            }
            period_seed = next_period_seed(&period_seed);
        }

        let mut nodes = vec![leaves];
        while nodes.last().unwrap().len() > 1 {
            let below = nodes.last().unwrap();
            let mut level = Vec::with_capacity(below.len() / 2);
            for pair in below.chunks(2) {
                level.push(hash_pair(&pair[0], &pair[1]));
            }
            nodes.push(level);
        }
        let root = nodes.last().unwrap()[0];

        let (sk, vk) = first.expect("at least one period");
        (
            MerkleKes {
                seed: *seed,
                sk,
                vk,
                period: 0,
                nodes,
            },
            root,
        )
    }

    fn sign(&mut self, msg: &[u8]) -> Self::Signature {
        MerkleSig {
            inner: S::sign(&mut self.sk, msg),
            vk: self.vk.clone(),
            auth: self.auth_path(self.period),
        }
    }

    fn update(&mut self) -> Result<(), Error> {
        if self.period + 1 >= Self::PERIODS {
            return Err(Error::Exhausted);
        }

        let next = next_period_seed(&self.seed);
        self.seed.zeroize();
        self.seed = next;

        // The previous period's secret key is dropped here, and nothing
        // retained can rebuild it: the chain link it came from is gone.
        let (sk, vk) = S::keygen(&key_seed(&self.seed));
        self.sk = sk;
        self.vk = vk;
        self.period += 1;
        Ok(())
    }

    fn period(&self) -> u32 {
        self.period
    }

    fn verify(pk: &Self::PublicKey, period: u32, msg: &[u8], sig: &Self::Signature) -> bool {
        if period >= Self::PERIODS || sig.auth.len() != H as usize {
            return false;
        }

        // The period fixes the leaf, so a signature made in one period cannot
        // be replayed in another even though the public key is the same shape.
        let mut node = leaf_node::<S>(&sig.vk);
        let mut index = period;
        for sibling in &sig.auth {
            node = if index & 1 == 0 {
                hash_pair(&node, sibling)
            } else {
                hash_pair(sibling, &node)
            };
            index >>= 1;
        }
        if &node != pk {
            return false;
        }

        S::verify(&sig.vk, msg, &sig.inner)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = S::sig_bytes(&sig.inner);
        out.extend_from_slice(&S::pk_bytes(&sig.vk));
        for node in &sig.auth {
            out.extend_from_slice(node);
        }
        out
    }
}

/// 64 periods, the depth mainnet uses.
pub type Merkle6<S> = MerkleKes<S, 6>;
