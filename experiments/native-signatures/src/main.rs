use std::{hint::black_box, time::Instant};
use fips204::traits::{KeyGen, SerDes, Signer as _, Verifier as _};
use rand_chacha::ChaCha20Rng;
use rand_core::{RngCore, SeedableRng};

const KEYS: usize = 100;
const SAMPLES: usize = 1000;
const ROUNDS: usize = 10;
const REPEATS: usize = 10;

trait Scheme {
    type Secret;
    type Public;
    type Signature;
    const NAME: &'static str;
    fn keygen(rng: &mut ChaCha20Rng) -> (Self::Public, Self::Secret);
    fn sign(sk: &Self::Secret, msg: &[u8; 32], rng: &mut ChaCha20Rng) -> Self::Signature;
    fn verify(pk: &Self::Public, msg: &[u8; 32], sig: &Self::Signature) -> bool;
}

macro_rules! ml_dsa_scheme {
    ($scheme:ident, $module:ident, $name:literal) => {
        struct $scheme;
        impl Scheme for $scheme {
            type Secret = fips204::$module::PrivateKey;
            type Public = [u8; fips204::$module::PK_LEN];
            type Signature = [u8; fips204::$module::SIG_LEN];
            const NAME: &'static str = $name;
            fn keygen(rng: &mut ChaCha20Rng) -> (Self::Public, Self::Secret) {
                let (pk, sk) = fips204::$module::KG::try_keygen_with_rng(rng).unwrap();
                (pk.into_bytes(), sk)
            }
            fn sign(sk: &Self::Secret, msg: &[u8; 32], rng: &mut ChaCha20Rng) -> Self::Signature {
                sk.try_sign_with_rng(rng, msg, &[]).unwrap()
            }
            fn verify(pk: &Self::Public, msg: &[u8; 32], sig: &Self::Signature) -> bool {
                fips204::$module::PublicKey::try_from_bytes(*pk).unwrap().verify(msg, sig, &[])
            }
        }
    };
}

ml_dsa_scheme!(MlDsa44, ml_dsa_44, "ML-DSA-44");
ml_dsa_scheme!(MlDsa87, ml_dsa_87, "ML-DSA-87");

struct Ed25519;
impl Scheme for Ed25519 {
    type Secret = ed25519_dalek::SigningKey;
    type Public = [u8; 32];
    type Signature = ed25519_dalek::Signature;
    const NAME: &'static str = "Ed25519";
    fn keygen(rng: &mut ChaCha20Rng) -> (Self::Public, Self::Secret) {
        let mut seed = [0; 32];
        rng.fill_bytes(&mut seed);
        let sk = Self::Secret::from_bytes(&seed);
        (sk.verifying_key().to_bytes(), sk)
    }
    fn sign(sk: &Self::Secret, msg: &[u8; 32], _: &mut ChaCha20Rng) -> Self::Signature {
        use ed25519_dalek::Signer;
        sk.sign(msg)
    }
    fn verify(pk: &Self::Public, msg: &[u8; 32], sig: &Self::Signature) -> bool {
        use ed25519_dalek::Verifier;
        ed25519_dalek::VerifyingKey::from_bytes(pk).unwrap().verify(msg, sig).is_ok()
    }
}

fn bench<S: Scheme>() {
    let pk_bytes = std::mem::size_of::<S::Public>();
    let sig_bytes = std::mem::size_of::<S::Signature>();
    let mut rng = ChaCha20Rng::from_entropy();
    let mut messages_rng = ChaCha20Rng::from_entropy();
    println!("{{\"type\":\"settings\",\"scheme\":\"{}\",\"verification_key_bytes\":{pk_bytes},\"signature_bytes\":{sig_bytes},\"keys\":{KEYS},\"message_bytes\":32,\"rounds\":{ROUNDS},\"signatures_per_round\":{SAMPLES},\"verifications_per_round\":{},\"warmup_signatures\":{SAMPLES},\"warmup_verifications\":{SAMPLES},\"clock\":\"std::time::Instant\"}}", S::NAME, SAMPLES * REPEATS);
    let start = Instant::now();
    let keys: Vec<_> = (0..KEYS).map(|_| S::keygen(&mut rng)).collect();
    let elapsed = start.elapsed().as_nanos();
    println!("{{\"type\":\"keygen\",\"operations\":{KEYS},\"total_ns\":{elapsed},\"mean_us\":{}}}", elapsed as f64 / KEYS as f64 / 1000.0);
    let mut messages = vec![[0; 32]; SAMPLES];
    for msg in &mut messages { messages_rng.fill_bytes(msg); }
    let mut signatures: Vec<_> = messages.iter().enumerate().map(|(i, msg)| S::sign(&keys[i % KEYS].1, msg, &mut rng)).collect();
    for i in 0..SAMPLES { assert!(S::verify(&keys[i % KEYS].0, &messages[i], &signatures[i])); }
    for round in 1..=ROUNDS {
        for msg in &mut messages { messages_rng.fill_bytes(msg); }
        let start = Instant::now();
        for i in 0..SAMPLES {
            signatures[i] = black_box(S::sign(black_box(&keys[i % KEYS].1), black_box(&messages[i]), &mut rng));
        }
        let sign_ns = start.elapsed().as_nanos();
        let start = Instant::now();
        for _ in 0..REPEATS {
            for i in 0..SAMPLES {
                assert!(black_box(S::verify(black_box(&keys[i % KEYS].0), black_box(&messages[i]), black_box(&signatures[i]))));
            }
        }
        let verify_ns = start.elapsed().as_nanos();
        for i in 0..SAMPLES {
            let mut bad = messages[i];
            bad[0] ^= 1;
            assert!(!S::verify(&keys[i % KEYS].0, &bad, &signatures[i]));
        }
        println!("{{\"type\":\"round\",\"round\":{round},\"sign_total_ns\":{sign_ns},\"verify_total_ns\":{verify_ns},\"sign_mean_us\":{},\"verify_mean_us\":{},\"valid_verifications\":{},\"modified_messages_rejected\":{SAMPLES}}}", sign_ns as f64 / SAMPLES as f64 / 1000.0, verify_ns as f64 / (SAMPLES * REPEATS) as f64 / 1000.0, SAMPLES * REPEATS);
    }
    println!("{{\"type\":\"complete\",\"ok\":true}}");
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("ed25519") => bench::<Ed25519>(),
        Some("mldsa44") => bench::<MlDsa44>(),
        Some("mldsa87") => bench::<MlDsa87>(),
        _ => panic!("usage: native-signatures ed25519|mldsa44|mldsa87"),
    }
}
