//! Benchmark-only deterministic keys. Install in crates/xmss/examples/.
//! Requires xmss-subtree-height.patch; never use these seeds in production.
use std::{hint::black_box, time::Instant};
use rand::{SeedableRng, rngs::StdRng};
use xmss::*;

fn message(epoch: u32) -> Message {
    let mut m = [0x5a; MESSAGE_LEN];
    m[..4].copy_from_slice(&epoch.to_le_bytes());
    m
}
fn emit(op: &str, epoch: u32, ns: u128, miss: bool) {
    println!("{{\"op\":\"{op}\",\"epoch\":{epoch},\"ns\":{ns},\"cache_miss\":{miss}}}");
}
fn check(pk: &XmssPublicKey, epoch: u32, sig: &XmssSignature) {
    let msg = message(epoch);
    verify(pk, &msg, sig, epoch).unwrap();
    let encoded = bincode::serialize(sig).unwrap();
    assert_eq!(encoded.len(), SIG_SIZE);
    let decoded: XmssSignature = bincode::deserialize(&encoded).unwrap();
    verify(pk, &msg, &decoded, epoch).unwrap();
    let mut bad_msg = msg;
    bad_msg[31] ^= 1;
    assert!(verify(pk, &bad_msg, sig, epoch).is_err());
    assert!(verify(pk, &msg, sig, epoch ^ 1).is_err());
    let mut bad_sig = sig.clone();
    bad_sig.merkle_proof[0][0] ^= 1;
    assert!(verify(pk, &msg, &bad_sig, epoch).is_err());
    let mut bad_pk = pk.clone();
    bad_pk.merkle_root[0] ^= 1;
    assert!(verify(&bad_pk, &msg, sig, epoch).is_err());
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let trial: u64 = args[1].parse().unwrap();
    let height: u32 = std::env::var("BENCH_XMSS_SUBTREE_HEIGHT").unwrap().parse().unwrap();
    assert!([8, 10, 12].contains(&height));
    let control = args.get(2).is_some_and(|a| a == "control");
    let start = 3_000_000_000u32;
    let slots = if control { 16_384 } else { 8_294_400 };
    let end = start + slots - 1;
    let width = 1u32 << height;
    parallel::init();
    let mut rng = StdRng::seed_from_u64(0x1ea0_0000 + trial);
    let (warm_sk, warm_pk) = key_gen(&mut rng, start, start + 15).unwrap();
    check(&warm_pk, start, &sign(&warm_sk, &message(start), start).unwrap());
    drop(warm_sk);
    let t = Instant::now();
    let (sk, pk) = key_gen(&mut rng, start, end).unwrap();
    emit("keygen", start, t.elapsed().as_nanos(), false);
    let top_nodes: u64 = (height..=32).map(|h| (u64::from(end) >> h) - (u64::from(start) >> h) + 1).sum();
    let top_bytes = top_nodes * DIGEST_LEN as u64;
    let cache_bytes = (2 * u64::from(width) - 1) * DIGEST_LEN as u64;
    let encoded_sk = bincode::serialize(&sk).unwrap();
    // Includes per-layer lengths and fixed key fields, but not the skipped cache.
    assert_eq!(encoded_sk.len() as u64, top_bytes + 72 + 8 * (33 - u64::from(height)));
    println!("{{\"op\":\"parameters\",\"height\":{height},\"trial\":{trial},\"start\":{start},\"end\":{end},\"slots\":{slots},\"threads\":{},\"top_hash_bytes\":{top_bytes},\"cached_subtree_hash_bytes\":{cache_bytes},\"serialized_secret_key_bytes\":{},\"public_key\":{:?},\"signature_bytes\":{SIG_SIZE}}}", parallel::num_threads(), encoded_sk.len(), pk.flatten());

    // Range edges, split boundaries and malformed inputs, outside timing.
    let base = start.div_ceil(4096) * 4096;
    for epoch in [start, end, base - 1, base, base + 255, base + 256, base + 1023, base + 1024, base + 4095, base + 4096] {
        check(&pk, epoch, &sign(&sk, &message(epoch), epoch).unwrap());
    }
    assert!(sign(&sk, &message(start - 1), start - 1).is_err());
    assert!(sign(&sk, &message(end + 1), end + 1).is_err());
    if control {
        println!("{{\"op\":\"checks\",\"status\":\"passed\",\"signatures\":10,\"tamper_rejections\":40}}");
        return;
    }

    let mut samples = Vec::new();
    // Identical epochs and messages across heights. Only the cached workload
    // is prewarmed; each sparse workload starts from a different cached subtree.
    for (op, offset, gap, count) in [
        ("sign_cached", 0u32, 1u32, 256u32),
        ("sign_gap256", 256 * 4096, 256, 128),
        ("sign_gap4096", 512 * 4096, 4096, 128),
    ] {
        let first = base + offset;
        let mut cached = None;
        if op == "sign_cached" {
            sk.prepare(first).unwrap();
            cached = Some(first >> height);
        }
        for i in 0..count {
            let epoch = first + i * gap;
            assert!(epoch <= end);
            let msg = message(epoch);
            let miss = cached != Some(epoch >> height);
            let t = Instant::now();
            let sig = sign(black_box(&sk), black_box(&msg), epoch).unwrap();
            emit(op, epoch, t.elapsed().as_nanos(), miss);
            cached = Some(epoch >> height);
            check(&pk, epoch, &sig);
            samples.push((epoch, msg, sig));
        }
    }
    // One vote per distinct subtree, explicitly preparing each before signing.
    for i in 0..128 {
        let epoch = base + 1024 * 4096 + i * 4096;
        assert!(epoch <= end);
        let t = Instant::now();
        sk.prepare(epoch).unwrap();
        emit("prepare", epoch, t.elapsed().as_nanos(), true);
        let msg = message(epoch);
        let t = Instant::now();
        let sig = sign(black_box(&sk), black_box(&msg), epoch).unwrap();
        emit("sign_prepared", epoch, t.elapsed().as_nanos(), false);
        check(&pk, epoch, &sig);
        samples.push((epoch, msg, sig));
    }
    for _ in 0..10 {
        let t = Instant::now();
        for (epoch, msg, sig) in &samples {
            black_box(verify(black_box(&pk), black_box(msg), black_box(sig), *epoch)).unwrap();
        }
        println!("{{\"op\":\"verify_batch\",\"calls\":{},\"ns\":{}}}", samples.len(), t.elapsed().as_nanos());
    }
    println!("{{\"op\":\"checks\",\"status\":\"passed\",\"signatures\":{},\"tamper_rejections\":{},\"out_of_range_rejections\":2}}", samples.len() + 10, (samples.len() + 10) * 4);
}
