//! Known-answer tests, pinning the XMSS candidate's output bytes.
//!
//! The round-trip tests elsewhere check that this implementation agrees with
//! itself, which is exactly what an optimisation pass cannot rely on: a change
//! that alters every hash consistently still round-trips. These values were
//! generated once and must not move unless the construction is deliberately
//! changed. They are not RFC 8391 vectors, since key generation here derives
//! leaf secrets from the period seed chain rather than a single `S_XMSS`.

use pq_kes::hash::hash;
use pq_kes::sum::Kes;
use pq_kes::xmss_single::XmssKes;

/// 4 periods of 8 signatures.
type Small = XmssKes<2, 3>;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(not(feature = "sha2"))]
const EXPECTED_ROOT: &str = "6523033e5aa44699917da4721cecde817b3d0e164c24fb733bd425e645675d1a";
#[cfg(not(feature = "sha2"))]
const EXPECTED_SIG: &str = "65846ed3a58a3631f9691415a54d3936ffe5153a97357d32e86f78aa7786ea9c";

#[cfg(feature = "sha2")]
const EXPECTED_ROOT: &str = "93c2e133735fc5888a55a6fc7f6bc6acafed2a2484afcbeea4d5dc7404ea13db";
#[cfg(feature = "sha2")]
const EXPECTED_SIG: &str = "cca86afc6ff2e305b7d490ab58408c8fd3f0a6af4c4cdcab29d1a3baacce83ca";

#[test]
fn root_and_signature_bytes_are_stable() {
    let (mut sk, pk) = Small::keygen(&[42u8; 32]);
    sk.update().expect("evolve");
    let sig = Small::sig_bytes(&sk.sign(b"known answer"));

    assert_eq!(hex(&pk.root), EXPECTED_ROOT, "tree root moved");
    assert_eq!(sig.len(), 4 + 32 + (67 + 5) * 32);
    assert_eq!(hex(&hash(&[&sig])), EXPECTED_SIG, "signature bytes moved");
}
