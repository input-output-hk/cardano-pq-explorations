//! Install as crates/sphincs/examples/bench_sphincs_individual.rs in leanVM b95e8945.
//! Deterministic test keys only; never use these seeds in production.
use std::{hint::black_box, time::Instant};
use rand::{SeedableRng, rngs::StdRng};
use sphincs::*;

fn message(index: u32) -> Message {
    let mut m = [0x5au8; MESSAGE_LEN];
    m[..4].copy_from_slice(&index.to_le_bytes());
    m
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let trial: u64 = args.get(1).expect("trial").parse().unwrap();
    let samples: usize = args.get(2).expect("samples").parse().unwrap();
    assert!(samples > 0 && samples <= 1024);
    parallel::init();
    let mut rng = StdRng::seed_from_u64(0x5f10_0000 + trial);
    let (warm_sk, warm_pk) = key_gen(&mut rng);
    let warm_sig = sign(&warm_sk, &message(u32::MAX)).unwrap();
    verify(&warm_pk, &message(u32::MAX), &warm_sig).unwrap();
    drop(warm_sk);
    let t = Instant::now();
    let (sk, pk) = key_gen(&mut rng);
    println!("{{\"op\":\"keygen\",\"trial\":{trial},\"ns\":{}}}", t.elapsed().as_nanos());
    assert_eq!(sk.to_bytes().len(), SECRET_KEY_SIZE);
    assert_eq!(pk.flatten().len(), PUB_KEY_SIZE);
    println!("{{\"op\":\"parameters\",\"trial\":{trial},\"budget\":16777216,\"positions\":67108864,\"workers\":{},\"secret_key_bytes\":{SECRET_KEY_SIZE},\"public_key_bytes\":{PUB_KEY_SIZE},\"signature_bytes\":{SIG_SIZE},\"public_cache_bytes\":{}}}", parallel::num_threads(), CACHE_LEN * N);
    let mut signatures = Vec::with_capacity(samples);
    for i in 0..samples {
        let msg = message(3_000_000_512 + i as u32);
        let t = Instant::now();
        let sig = sign(black_box(&sk), black_box(&msg)).unwrap();
        println!("{{\"op\":\"sign\",\"trial\":{trial},\"sample\":{i},\"ns\":{}}}", t.elapsed().as_nanos());
        verify(&pk, &msg, &sig).unwrap();
        let decoded = SphincsSignature::from_bytes(&sig.to_bytes());
        assert_eq!(sig, decoded);
        verify(&SphincsPublicKey::from_bytes(&pk.flatten()), &msg, &decoded).unwrap();
        signatures.push((msg, sig));
    }
    for batch in 0..10 {
        let t = Instant::now();
        for _ in 0..10 {
            for (msg, sig) in &signatures {
                black_box(verify(black_box(&pk), black_box(msg), black_box(sig))).unwrap();
            }
        }
        println!("{{\"op\":\"verify_batch\",\"trial\":{trial},\"batch\":{batch},\"calls\":{},\"ns\":{}}}", samples * 10, t.elapsed().as_nanos());
    }
    for (msg, sig) in &signatures {
        let mut bad_msg = *msg;
        bad_msg[31] ^= 1;
        assert!(verify(&pk, &bad_msg, sig).is_err());
        let mut bad_sig = sig.clone();
        bad_sig.randomizer[0] ^= 1;
        assert!(verify(&pk, msg, &bad_sig).is_err());
        let mut bad_sig = sig.clone();
        bad_sig.paths[0][0] ^= 1;
        assert!(verify(&pk, msg, &bad_sig).is_err());
        let mut bad_sig = sig.clone();
        bad_sig.fts.secrets[0][0] ^= 1;
        assert!(verify(&pk, msg, &bad_sig).is_err());
        let mut bad_pk = pk.clone();
        bad_pk.root[0] ^= 1;
        assert!(verify(&bad_pk, msg, sig).is_err());
    }
    assert_eq!(sign(&sk, &signatures[0].0).unwrap(), signatures[0].1);
    println!("{{\"op\":\"checks\",\"trial\":{trial},\"positive_signatures\":{samples},\"serialization_roundtrips\":{samples},\"negative_verifications\":{},\"deterministic_repeat\":true,\"status\":\"passed\"}}", samples * 5);
}
