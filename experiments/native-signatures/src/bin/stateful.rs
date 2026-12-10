//! Standalone stateful signatures; never reuse a one-time key during timing.
use pq_kes::{leaf::PeriodScheme, lms::Lms, xmss::{Xmss, XmssPk, XmssSig}};
use rand_chacha::ChaCha20Rng;
use rand_core::{RngCore, SeedableRng};
use std::{hint::black_box, time::Instant};

const SAMPLES: usize = 1024;
const ROUNDS: usize = 10;
const REPEATS: usize = 10;

trait Bench: PeriodScheme {
    const PARAMETER_SET: &'static str;
    const PK_LEN: usize;
    const SIG_LEN: usize;
    fn wire_pk(pk: &Self::PublicKey) -> Vec<u8>;
    fn verify_wire(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool;
    fn index(sig: &Self::Signature) -> u32;
}

impl Bench for Lms<4, 10> {
    const PARAMETER_SET: &'static str = "LMS_SHA256_M32_H10/LMOTS_SHA256_N32_W4";
    const PK_LEN: usize = 56;
    const SIG_LEN: usize = 2508;
    fn wire_pk(pk: &Self::PublicKey) -> Vec<u8> { Self::pk_bytes(pk) }
    fn verify_wire(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool { Self::verify_bytes(pk, msg, sig) }
    fn index(sig: &Self::Signature) -> u32 { sig.q }
}

impl Bench for Xmss<10> {
    const PARAMETER_SET: &'static str = "XMSS-SHA2_10_256";
    const PK_LEN: usize = 68;
    const SIG_LEN: usize = 2500;
    fn wire_pk(pk: &Self::PublicKey) -> Vec<u8> {
        // RFC 8391 public-key OID for XMSS-SHA2_10_256.
        let mut bytes = 1u32.to_be_bytes().to_vec();
        bytes.extend(Self::pk_bytes(pk));
        bytes
    }
    fn verify_wire(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool {
        if pk.len() != Self::PK_LEN || sig.len() != Self::SIG_LEN || pk[..4] != 1u32.to_be_bytes() {
            return false;
        }
        let key = XmssPk { root: pk[4..36].try_into().unwrap(), pub_seed: pk[36..68].try_into().unwrap() };
        let mut wots = [[0u8; 32]; 67];
        for (dst, src) in wots.iter_mut().zip(sig[36..2180].chunks_exact(32)) { dst.copy_from_slice(src); }
        let signature = XmssSig {
            index: u32::from_be_bytes(sig[..4].try_into().unwrap()),
            r: sig[4..36].try_into().unwrap(),
            wots,
            auth: sig[2180..].chunks_exact(32).map(|c| c.try_into().unwrap()).collect(),
        };
        Self::verify(&key, msg, &signature)
    }
    fn index(sig: &Self::Signature) -> u32 { sig.index }
}

fn field(text: &str, name: &str) -> Vec<u8> {
    let marker = format!("pub const {name}:");
    let suffix = &text[text.find(&marker).expect("vector field")..];
    let hex = suffix.split("#\"").nth(1).unwrap().split('"').next().unwrap();
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i+2], 16).unwrap()).collect()
}

fn conformance() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../hash-sigs-plutus/lib");
    let text = std::fs::read_to_string(base.join("xmss/vectors_reference.ak")).unwrap();
    let mut pk = 1u32.to_be_bytes().to_vec();
    pk.extend(field(&text, "root"));
    pk.extend(field(&text, "seed"));
    for (index, suffix) in [(0u32,""),(1,"_1"),(2,"_2"),(250,"_250"),(511,"_511"),(520,"_520")] {
        let msg = field(&text, &format!("msg{suffix}"));
        let mut sig = index.to_be_bytes().to_vec();
        for name in ["r", "sig", "auth"] { sig.extend(field(&text, &format!("{name}{suffix}"))); }
        assert!(Xmss::<10>::verify_wire(&pk, &msg, &sig), "XMSS reference index {index}");
        let mut bad = msg.clone(); bad.push(1);
        assert!(!Xmss::<10>::verify_wire(&pk, &bad, &sig));
        sig[100] ^= 1;
        assert!(!Xmss::<10>::verify_wire(&pk, &msg, &sig));
    }
    let text = std::fs::read_to_string(base.join("vectors_lms_reference.ak")).unwrap();
    let mut pk = 6u32.to_be_bytes().to_vec();
    pk.extend(3u32.to_be_bytes());
    pk.extend(field(&text, "ident")); pk.extend(field(&text, "root"));
    let mut sig = 3u32.to_be_bytes().to_vec();
    sig.extend(3u32.to_be_bytes());
    sig.extend(field(&text, "c")); sig.extend(field(&text, "y"));
    sig.extend(6u32.to_be_bytes()); sig.extend(field(&text, "path"));
    let msg = field(&text, "msg");
    assert!(Lms::<4,10>::verify_wire(&pk, &msg, &sig));
    let mut bad = msg.clone(); bad.push(1);
    assert!(!Lms::<4,10>::verify_wire(&pk, &bad, &sig));
    sig[100] ^= 1;
    assert!(!Lms::<4,10>::verify_wire(&pk, &msg, &sig));
    println!("{{\"type\":\"conformance\",\"xmss_reference_vectors\":6,\"lms_rfc_vectors\":1,\"altered_messages_rejected\":7,\"altered_signatures_rejected\":7,\"ok\":true}}");
}

fn bench<S: Bench>() {
    let mut rng = ChaCha20Rng::from_entropy();
    println!("{{\"type\":\"settings\",\"scheme\":\"{}\",\"parameter_set\":\"{}\",\"message_bytes\":32,\"rounds\":{ROUNDS},\"keys_per_round\":1,\"signatures_per_round\":{SAMPLES},\"verifications_per_round\":{},\"warmup_keys\":1,\"public_key_bytes\":{},\"signature_bytes\":{},\"clock\":\"std::time::Instant\"}}",S::NAME,S::PARAMETER_SET,SAMPLES*REPEATS,S::PK_LEN,S::SIG_LEN);
    for round in 0..=ROUNDS {
        let mut seed = [0u8;32]; rng.fill_bytes(&mut seed);
        let start = Instant::now();
        let (mut sk, pk) = S::keygen(&seed);
        let keygen_ns = start.elapsed().as_nanos();
        let pk = S::wire_pk(&pk);
        assert_eq!(pk.len(), S::PK_LEN);
        let mut messages = vec![[0u8;32];SAMPLES];
        for msg in &mut messages { rng.fill_bytes(msg); }
        let mut signatures = Vec::with_capacity(SAMPLES);
        let start = Instant::now();
        for (i,msg) in messages.iter().enumerate() {
            let sig = black_box(S::sign(black_box(&mut sk), black_box(msg)));
            assert_eq!(S::index(&sig), i as u32);
            signatures.push(S::sig_bytes(&sig));
        }
        let sign_ns = start.elapsed().as_nanos();
        assert_eq!(S::spent(&sk),1024);
        assert!(signatures.iter().all(|s| s.len()==S::SIG_LEN));
        let repeats = if round == 0 { 1 } else { REPEATS };
        let start = Instant::now();
        for _ in 0..repeats {
            for (msg,sig) in messages.iter().zip(&signatures) {
                assert!(black_box(S::verify_wire(black_box(&pk),black_box(msg),black_box(sig))));
            }
        }
        let verify_ns = start.elapsed().as_nanos();
        for (msg,sig) in messages.iter().zip(&signatures) {
            let mut bad = *msg; bad[0] ^= 1;
            assert!(!S::verify_wire(&pk,&bad,sig));
        }
        if round > 0 {
            println!("{{\"type\":\"round\",\"round\":{round},\"keygen_ns\":{keygen_ns},\"sign_total_ns\":{sign_ns},\"verify_total_ns\":{verify_ns},\"sign_mean_us\":{},\"verify_mean_us\":{},\"valid_verifications\":{},\"modified_messages_rejected\":{SAMPLES},\"first_index\":0,\"last_index\":1023}}",sign_ns as f64/SAMPLES as f64/1000.0,verify_ns as f64/(SAMPLES*repeats) as f64/1000.0,SAMPLES*repeats);
        }
    }
    println!("{{\"type\":\"complete\",\"ok\":true}}");
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("check") => conformance(),
        Some("lms") => bench::<Lms<4,10>>(),
        Some("xmss") => bench::<Xmss<10>>(),
        _ => panic!("usage: stateful check|lms|xmss"),
    }
}
