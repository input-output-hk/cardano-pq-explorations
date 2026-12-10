// prints verify hash counts for the gen_aiken_fd24 vectors
use pq_sphincs::hash::{stats, ThashMode};
use pq_sphincs::params::Params;
use pq_sphincs::{seed_keypair, sign_detached, verify_detached};

fn one(prefix: &str, p: &Params, seed_mul: u8, msg_mul: u8) {
    let mode = ThashMode::Sha2Simple;
    let n = p.n;
    for (sm, mm, tag) in [(seed_mul, msg_mul, "1"), (seed_mul.wrapping_add(6).wrapping_sub(6).wrapping_add(6), msg_mul.wrapping_add(8), "2")] {
        let (sm, mm) = if tag == "1" { (seed_mul, msg_mul) } else { (seed_mul.wrapping_add(6), msg_mul.wrapping_add(8)) };
        let seed: Vec<u8> = (0u8..3 * n as u8).map(|i| i.wrapping_mul(sm).wrapping_add(if tag=="1" {3} else {1})).collect();
        let (pk, sk) = seed_keypair(p, mode, &seed);
        let msg: Vec<u8> = (0u8..32).map(|i| i.wrapping_mul(mm).wrapping_add(if tag=="1" {5} else {17})).collect();
        let sig = sign_detached(p, mode, &sk, &msg, &pk[..n]);
        stats::reset();
        assert!(verify_detached(p, mode, &sig, &msg, &pk));
        println!("{prefix} vec{tag}: {} verify hashes", stats::hash_calls());
        let _ = sm; let _ = mm;
    }
}

fn main() {
    one("b10", &Params { n: 16, full_height: 24, d: 3, fors_height: 12, fors_trees: 11, w: 16 }, 7, 11);
    one("e2", &Params { n: 16, full_height: 32, d: 4, fors_height: 10, fors_trees: 15, w: 32 }, 13, 3);
    one("e6", &Params { n: 16, full_height: 32, d: 4, fors_height: 13, fors_trees: 11, w: 16 }, 19, 23);
}
