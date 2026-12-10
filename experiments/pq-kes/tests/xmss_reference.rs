//! Verify independent XMSS-SHA2_10_256 signatures from the official
//! xmss-reference C implementation, shared with the Aiken conformance suite.
//! These test verification, not our KES-specific seed derivation or slot-XMSS.

#![cfg(feature = "sha2")]

use pq_kes::leaf::PeriodScheme;
use pq_kes::xmss::{Xmss, XmssPk, XmssSig};

const VECTORS: &str = include_str!("../../hash-sigs-plutus/lib/xmss/vectors_reference.ak");
const CASES: [(u32, usize); 6] = [(0, 32), (1, 0), (2, 1), (250, 64), (511, 100), (520, 333)];

fn constant(name: &str) -> &str {
    VECTORS
        .split_once(&format!("pub const {name}:"))
        .unwrap_or_else(|| panic!("missing reference constant {name}"))
        .1
        .split_once('=')
        .expect("constant assignment")
        .1
        .trim_start()
}

fn bytes(name: &str) -> Vec<u8> {
    let hex = constant(name)
        .strip_prefix("#\"")
        .expect("hex byte array")
        .split_once('"')
        .expect("closing quote")
        .0;
    assert_eq!(hex.len() % 2, 0, "odd hex length for {name}");
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex byte"))
        .collect()
}

fn field(name: &str, index: u32) -> String {
    if index == 0 {
        name.to_owned()
    } else {
        format!("{name}_{index}")
    }
}

fn vector(index: u32, message_len: usize) -> (XmssPk, Vec<u8>, XmssSig) {
    let stored_index: u32 = constant(&field("idx", index))
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .expect("reference leaf index");
    assert_eq!(stored_index, index);
    let msg = bytes(&field("msg", index));
    assert_eq!(msg.len(), message_len);
    let wots = bytes(&field("sig", index));
    let auth = bytes(&field("auth", index));
    assert_eq!(wots.len(), 67 * 32);
    assert_eq!(auth.len(), 10 * 32);
    let pk = XmssPk {
        root: bytes("root").try_into().expect("32-byte root"),
        pub_seed: bytes("seed").try_into().expect("32-byte public seed"),
    };
    let sig = XmssSig {
        index,
        r: bytes(&field("r", index))
            .try_into()
            .expect("32-byte randomizer"),
        wots: std::array::from_fn(|i| wots[i * 32..(i + 1) * 32].try_into().unwrap()),
        auth: auth
            .chunks_exact(32)
            .map(|node| node.try_into().unwrap())
            .collect(),
    };
    (pk, msg, sig)
}

#[test]
fn accepts_official_reference_signatures() {
    for (index, message_len) in CASES {
        let (pk, msg, sig) = vector(index, message_len);
        assert!(
            Xmss::<10>::verify(&pk, &msg, &sig),
            "reference index {index}"
        );

        // Match the reference components in the RFC signature layout.
        let mut expected = index.to_be_bytes().to_vec();
        expected.extend(bytes(&field("r", index)));
        expected.extend(bytes(&field("sig", index)));
        expected.extend(bytes(&field("auth", index)));
        assert_eq!(expected.len(), 2500);
        assert_eq!(Xmss::<10>::sig_bytes(&sig), expected);
    }
}

#[test]
fn rejects_tampered_reference_inputs() {
    for (index, message_len) in CASES {
        let (pk, msg, sig) = vector(index, message_len);
        let mut bad_msg = msg.clone();
        bad_msg.push(0); // Also changes the empty-message vector.
        assert!(
            !Xmss::<10>::verify(&pk, &bad_msg, &sig),
            "message, index {index}"
        );

        let mut bad_pk = pk.clone();
        bad_pk.root[0] ^= 1;
        assert!(
            !Xmss::<10>::verify(&bad_pk, &msg, &sig),
            "root, index {index}"
        );
        let mut bad_pk = pk.clone();
        bad_pk.pub_seed[0] ^= 1;
        assert!(
            !Xmss::<10>::verify(&bad_pk, &msg, &sig),
            "public seed, index {index}"
        );

        for component in ["index", "randomizer", "WOTS", "authentication path"] {
            let mut bad = sig.clone();
            match component {
                "index" => bad.index ^= 1,
                "randomizer" => bad.r[0] ^= 1,
                "WOTS" => bad.wots[0][0] ^= 1,
                "authentication path" => bad.auth[0][0] ^= 1,
                _ => unreachable!(),
            }
            assert!(
                !Xmss::<10>::verify(&pk, &msg, &bad),
                "{component}, index {index}"
            );
        }
    }
}

#[test]
fn rejects_out_of_range_indices_and_wrong_path_lengths() {
    let (pk, msg, sig) = vector(520, 333);
    let mut bad = sig.clone();
    bad.index = 1 << 10;
    assert!(!Xmss::<10>::verify(&pk, &msg, &bad));

    let mut bad = sig.clone();
    bad.auth.pop();
    assert!(!Xmss::<10>::verify(&pk, &msg, &bad));
    let mut bad = sig.clone();
    bad.auth.push([0; 32]);
    assert!(!Xmss::<10>::verify(&pk, &msg, &bad));
}
