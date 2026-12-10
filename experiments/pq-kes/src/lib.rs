//! Proof of concept for the post-quantum KES candidates of
//! `reports/PQ-PRAOS.md` §2b.
//!
//! What this measures is signature size, which transfers directly to the
//! header budget of §5, and relative speed, which does not: mainnet runs the
//! Haskell `cardano-base` implementation, and the mlocked-memory footprint
//! depends on how that handles secure memory, so both have to be measured
//! there before a scheme is chosen.
//!
//! The four §2b candidates, in the report's order:
//!
//! 1. **A stateless few-time SLH-DSA leaf** (`fd24`, over the sibling
//!    `pq-sphincs` crate): reduced-budget FIPS 205 parameter sets sized for
//!    2^10 signatures per period, many-time within the period without any
//!    counter, at LMS-to-ML-DSA sizes.
//! 2. **Sum composition over ML-DSA**, the existing construction with a
//!    lattice leaf (`sum` with `leaf::MlDsa44Leaf`), lean only with the
//!    hashed-pk wrapper (`leaf::Hashed`) or its compact form (`sum_compact`).
//! 3. **A hash-based tree of one-time keys per period**: LMS (`lms`, the
//!    preferred instantiation) or XMSS (`xmss`, over `wots`, `adrs` and
//!    `tree`), each period a standalone RFC-conformant keypair composed with
//!    `sum`; `xmss_single` puts every period in one tree instead, 256 B
//!    smaller and the only shape whose key generation matches nothing in the
//!    standard.
//! 4. **Slot-indexed one-time keys per period**: a Merkle tree of one-time
//!    keys indexed by slot offset, the counter replaced by the slot plus a
//!    monotonic guard. `slot_ots` uses target-sum WOTS+C at 16-byte hashes
//!    (one-tree and two-tree shapes); `slot_lms` uses stock RFC 8554 LM-OTS
//!    and LMS hashing at the non-RFC height 17.
//!
//! Beside them: `merkle`, a Merkle tree over one-period keys, formerly a §2b
//! candidate and since subsumed by the compact composition over committed
//! leaves; and `sum_cached`, the evolution cache.
//!
//! Instantiating the generic composition with an Ed25519 leaf reproduces
//! mainnet's `Sum6KES`, which is what makes the ML-DSA numbers trustworthy:
//! see `tests/baseline.rs`.

pub mod adrs;
pub mod fd24;
pub mod hash;
pub mod leaf;
pub mod lms;
pub mod merkle;
pub mod slot_lms;
pub mod slot_ots;
pub mod sum;
pub mod sum_cached;
pub mod sum_compact;
pub mod tree;
pub mod wots;
pub mod xmss;
pub mod xmss_single;
