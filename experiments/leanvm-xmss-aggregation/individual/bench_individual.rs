//! Install as crates/xmss/examples/bench_individual.rs in leanVM b95e8945.
//! Deterministic benchmark keys only: never use these seeds in production.
use std::{hint::black_box, time::Instant};
use rand::{SeedableRng, rngs::StdRng};
use xmss::*;

fn message(epoch: u32) -> Message {
    let mut m = [0x5au8; MESSAGE_LEN];
    m[..4].copy_from_slice(&epoch.to_le_bytes());
    m
}
fn emit(op: &str, trial: u64, sample: usize, epoch: u32, ns: u128) {
    println!("{{\"op\":\"{op}\",\"trial\":{trial},\"sample\":{sample},\"epoch\":{epoch},\"ns\":{ns}}}");
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let slots: u32 = args.get(1).expect("slots").parse().unwrap();
    let trial: u64 = args.get(2).expect("trial").parse().unwrap();
    let samples: usize = args.get(3).expect("samples").parse().unwrap();
    let start: u32 = 3_000_000_000;
    let end = start.checked_add(slots - 1).unwrap();
    assert!(slots >= 16 && samples > 0 && samples <= 1024);
    let split = ((slots as f64).log2().ceil() as u32).div_ceil(2);
    let width = 1u32 << split;
    let first_aligned = start.div_ceil(width) * width;
    // With the 16-slot control, use the entire range, including cache transitions.
    let signing_start = if slots == 16 { start } else { first_aligned };
    assert!(signing_start + samples as u32 <= end + 1);
    parallel::init();
    let mut rng = StdRng::seed_from_u64(0x1ea0_0000 + trial);
    // Small warmup initializes hashing and allocator paths, without generating
    // or retaining any part of the measured key.
    let (warm_sk, warm_pk) = key_gen(&mut rng, start, start + 15).unwrap();
    let warm_sig = sign(&warm_sk, &message(start), start).unwrap();
    verify(&warm_pk, &message(start), &warm_sig, start).unwrap();
    drop(warm_sk);
    let t = Instant::now();
    let (sk, pk) = key_gen(&mut rng, start, end).unwrap();
    let keygen_ns = t.elapsed().as_nanos();
    emit("keygen", trial, 0, start, keygen_ns);
    let encoded_sk = bincode::serialize(&sk).unwrap();
    let encoded_pk = bincode::serialize(&pk).unwrap();
    println!("{{\"op\":\"parameters\",\"trial\":{trial},\"slots\":{slots},\"start\":{start},\"end\":{end},\"workers\":{},\"subtree_slots\":{width},\"secret_key_bytes\":{},\"public_key_bytes\":{}}}", parallel::num_threads(), encoded_sk.len(), encoded_pk.len());
    // First call includes the empty-cache subtree construction and grinding.
    let t = Instant::now();
    let first_sig = sign(&sk, &message(start), start).unwrap();
    emit("sign_first", trial, 0, start, t.elapsed().as_nanos());
    verify(&pk, &message(start), &first_sig, start).unwrap();
    assert_eq!(bincode::serialize(&first_sig).unwrap().len(), SIG_SIZE);
    let mut signatures = Vec::with_capacity(samples);
    sk.prepare(signing_start).unwrap();
    for i in 0..samples {
        let epoch = signing_start + i as u32;
        let msg = message(epoch);
        let t = Instant::now();
        let sig = sign(black_box(&sk), black_box(&msg), epoch).unwrap();
        emit("sign_sequential", trial, i, epoch, t.elapsed().as_nanos());
        verify(&pk, &msg, &sig, epoch).unwrap();
        signatures.push((epoch, msg, sig));
    }
    // Repeat verification in ten batches; keys/signatures are warm in memory.
    for batch in 0..10 {
        let t = Instant::now();
        for _ in 0..10 {
            for (epoch, msg, sig) in &signatures {
                black_box(verify(black_box(&pk), black_box(msg), black_box(sig), *epoch)).unwrap();
            }
        }
        println!("{{\"op\":\"verify_batch\",\"trial\":{trial},\"batch\":{batch},\"calls\":{},\"ns\":{}}}", samples * 10, t.elapsed().as_nanos());
    }
    // Sample separate subtree transitions, preserving the per-epoch message.
    let mut cold = 0;
    for i in 1..=8u32 {
        let Some(epoch) = first_aligned.checked_add(i * width) else { break };
        if epoch > end { break; }
        let t = Instant::now();
        let sig = sign(&sk, &message(epoch), epoch).unwrap();
        emit("sign_new_subtree", trial, i as usize, epoch, t.elapsed().as_nanos());
        verify(&pk, &message(epoch), &sig, epoch).unwrap();
        cold += 1;
    }
    // prepare() lets an application pay the subtree construction before signing.
    if slots > 16 {
        let epoch = first_aligned + 10 * width;
        assert!(epoch <= end);
        let t = Instant::now();
        sk.prepare(epoch).unwrap();
        emit("prepare_new_subtree", trial, 0, epoch, t.elapsed().as_nanos());
        let t = Instant::now();
        let sig = sign(&sk, &message(epoch), epoch).unwrap();
        emit("sign_after_prepare", trial, 0, epoch, t.elapsed().as_nanos());
        verify(&pk, &message(epoch), &sig, epoch).unwrap();
    }
    for (epoch, msg, sig) in &signatures {
        let mut bad = *msg;
        bad[31] ^= 1;
        assert!(verify(&pk, &bad, sig, *epoch).is_err());
        assert!(verify(&pk, msg, sig, epoch ^ 1).is_err());
        let mut bad_sig = sig.clone();
        bad_sig.merkle_proof[0][0] ^= 1;
        assert!(verify(&pk, msg, &bad_sig, *epoch).is_err());
        let mut bad_pk = pk.clone();
        bad_pk.merkle_root[0] ^= 1;
        assert!(verify(&bad_pk, msg, sig, *epoch).is_err());
    }
    assert!(sign(&sk, &message(start - 1), start - 1).is_err());
    assert!(sign(&sk, &message(end + 1), end + 1).is_err());
    println!("{{\"op\":\"checks\",\"trial\":{trial},\"positive_signatures\":{},\"negative_verifications\":{},\"out_of_range_rejections\":2,\"signature_bytes\":{SIG_SIZE},\"status\":\"passed\"}}", 1 + samples + cold + usize::from(slots > 16), samples * 4);
}
