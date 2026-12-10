//! Phase-4 benchmark: sizes, timings, hash counts and grinding statistics
//! for the SLH-DSA baseline, SPHINCS+C, and (WOTS+C +) PORS+FP across the
//! pinned parameter sets (PARAMETERS.md).
//!
//! Run: cargo run --release --bin bench            (full, several minutes)
//!      cargo run --release --bin bench -- --quick (fewer iterations)
//!
//! Hash counts are primitive invocations (see hash::stats), not
//! compression calls — KN25's "compr." column uses a different convention.
//! Grinding trials are read back out of the signatures themselves (the
//! counters are part of the wire format).

use std::time::Instant;

use pq_sphincs::hash::stats;
use pq_sphincs::params_c::COUNTER_SIZE;
use pq_sphincs::*;

#[derive(Clone)]
enum Scheme {
    Plain(Params),
    C(ParamsC),
    Fp(ParamsFp),
}

struct Row {
    name: &'static str,
    mode: ThashMode,
    scheme: Scheme,
    budget: &'static str,
}

fn mode_name(m: ThashMode) -> &'static str {
    match m {
        ThashMode::ShakeRobust => "shake-robust",
        ThashMode::ShakeSimple => "shake-simple",
        ThashMode::Sha2Simple => "sha2-simple",
    }
}

struct Measured {
    sig_bytes: usize,
    kg_ms: f64,
    sign_ms: Vec<f64>,
    verify_ms: f64,
    kg_hashes: u64,
    sign_hashes: Vec<u64>,
    verify_hashes: u64,
    grind_fts: Vec<u64>,
    grind_wots: Vec<u64>,
}

fn median(xs: &[f64]) -> f64 {
    let mut v = xs.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn bench_row(row: &Row, sign_iters: usize, verify_iters: usize) -> Measured {
    let (seed_len, n) = match &row.scheme {
        Scheme::Plain(p) => (p.seed_bytes(), p.n),
        Scheme::C(pc) => (pc.seed_bytes(), pc.base.n),
        Scheme::Fp(fp) => (fp.seed_bytes(), fp.pc.base.n),
    };
    let seed: Vec<u8> = (0..seed_len as u8).collect();

    stats::reset();
    let t0 = Instant::now();
    let (pk, sk) = match &row.scheme {
        Scheme::Plain(p) => seed_keypair(p, row.mode, &seed),
        Scheme::C(pc) => seed_keypair_c(pc, row.mode, &seed),
        Scheme::Fp(fp) => seed_keypair_fp(fp, row.mode, &seed),
    };
    let kg_ms = t0.elapsed().as_secs_f64() * 1e3;
    let kg_hashes = stats::hash_calls();

    let mut sign_ms = Vec::new();
    let mut sign_hashes = Vec::new();
    let mut grind_fts = Vec::new();
    let mut grind_wots = Vec::new();
    let mut first_sig = Vec::new();

    for i in 0..sign_iters {
        let msg = format!("bench message {i}").into_bytes();
        let optrand = vec![i as u8 + 1; n];
        stats::reset();
        let t0 = Instant::now();
        let sig = match &row.scheme {
            Scheme::Plain(p) => sign_detached(p, row.mode, &sk, &msg, &optrand),
            Scheme::C(pc) => sign_detached_c(pc, row.mode, &sk, &msg, &optrand).unwrap(),
            Scheme::Fp(fp) => sign_detached_fp(fp, row.mode, &sk, &msg, &optrand).unwrap(),
        };
        sign_ms.push(t0.elapsed().as_secs_f64() * 1e3);
        sign_hashes.push(stats::hash_calls());

        // Grinding trials, read back from the signature's counters.
        match &row.scheme {
            Scheme::Plain(_) => {}
            Scheme::C(pc) => {
                let p = &pc.base;
                grind_fts.push(u32::from_be_bytes(sig[n..n + 4].try_into().unwrap()) as u64);
                let layer = pc.wots_bytes() + p.tree_height() as usize * n + COUNTER_SIZE;
                let base = n + COUNTER_SIZE + p.fors_bytes();
                let total: u64 = (0..p.d as usize)
                    .map(|l| {
                        let off = base + (l + 1) * layer - COUNTER_SIZE;
                        u32::from_be_bytes(sig[off..off + 4].try_into().unwrap()) as u64
                    })
                    .sum();
                grind_wots.push(total);
            }
            Scheme::Fp(fp) => {
                let p = &fp.pc.base;
                grind_fts
                    .push(u32::from_be_bytes(sig[n..n + 4].try_into().unwrap()) as u64 + 1);
                let layer = fp.pc.wots_bytes() + p.tree_height() as usize * n + COUNTER_SIZE;
                let base = n + COUNTER_SIZE + (fp.k as usize + fp.m_max as usize) * n;
                let total: u64 = (0..p.d as usize)
                    .map(|l| {
                        let off = base + (l + 1) * layer - COUNTER_SIZE;
                        u32::from_be_bytes(sig[off..off + 4].try_into().unwrap()) as u64
                    })
                    .sum();
                grind_wots.push(total);
            }
        }
        if i == 0 {
            first_sig = sig;
        }
    }

    let msg0 = b"bench message 0".to_vec();
    stats::reset();
    let t0 = Instant::now();
    for _ in 0..verify_iters {
        let ok = match &row.scheme {
            Scheme::Plain(p) => verify_detached(p, row.mode, &first_sig, &msg0, &pk),
            Scheme::C(pc) => verify_detached_c(pc, row.mode, &first_sig, &msg0, &pk),
            Scheme::Fp(fp) => verify_detached_fp(fp, row.mode, &first_sig, &msg0, &pk),
        };
        assert!(ok, "verification failed for {}", row.name);
    }
    let verify_ms = t0.elapsed().as_secs_f64() * 1e3 / verify_iters as f64;
    let verify_hashes = stats::hash_calls() / verify_iters as u64;

    Measured {
        sig_bytes: first_sig.len(),
        kg_ms,
        sign_ms,
        verify_ms,
        kg_hashes,
        sign_hashes,
        verify_hashes,
        grind_fts,
        grind_wots,
    }
}

fn main() {
    let quick = std::env::args().any(|a| a == "--quick");
    let (sign_iters, verify_iters) = if quick { (2, 5) } else { (5, 20) };
    // --only <substr>: bench only the rows whose name contains <substr>.
    let args: Vec<String> = std::env::args().collect();
    let only = args
        .iter()
        .position(|a| a == "--only")
        .map(|i| args[i + 1].clone());

    // KN25 reduced-budget rows: (h, d, a, k, w) from the paper's tables,
    // m_max from the Blockstream model (scheme_metrics), swn = len(w-1)/2
    // which coincides with the model's S_{w,n}.
    let kn25_fp = |h, d, a: u32, k: u32, w, m_max| ParamsFp {
        pc: ParamsC {
            base: Params { n: 16, full_height: h, d, fors_height: 0, fors_trees: 0, w },
            wots_zero_bits: 0,
            fors_zero_last_bits: 0,
        },
        t: k * (1 << a),
        k,
        m_max,
    };

    let rows = vec![
        Row { name: "SLH-DSA-128s (baseline)", mode: ThashMode::ShakeRobust, budget: "2^64",
              scheme: Scheme::Plain(Params::shake_128s()) },
        Row { name: "SLH-DSA-128s (baseline)", mode: ThashMode::Sha2Simple, budget: "2^64",
              scheme: Scheme::Plain(Params::shake_128s()) },
        // SP 800-230 ipd: budget-only reduction, FIPS 205 mechanisms
        // unchanged. Single-layer hypertree, so signing rebuilds the whole
        // 2^22-leaf tree (the draft's "sign-once, verify-many" trade).
        Row { name: "SLH-DSA-128-24 (SP 800-230 ipd)", mode: ThashMode::Sha2Simple, budget: "2^24",
              scheme: Scheme::Plain(Params::slh_dsa_128_24()) },
        // Fluhrer-Dang B-10 (Table 3): budget-only 2^20 set optimized for
        // signing speed under a 10^6-hash bound, w = 16, 17x overuse safety.
        Row { name: "FD24 B-10", mode: ThashMode::Sha2Simple, budget: "2^20",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 24, d: 3, fors_height: 12, fors_trees: 11, w: 16 }) },
        // Fluhrer-Dang B-7 (Table 3): the cheapest-verify plain set of the
        // 2^20 selection (d = 2, w = 16), at the price of 4x overuse safety.
        Row { name: "FD24 B-7", mode: ThashMode::Sha2Simple, budget: "2^20",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 18, d: 2, fors_height: 13, fors_trees: 13, w: 16 }) },
        // Fluhrer-Dang E-2 / E-6 (Table 7): the 2^30-budget picks. E-2 is
        // near-minimal size at w = 32 (log2 w = 5, the bit-stream base_2b
        // path); E-6 trades 272 B for w = 16 verification.
        Row { name: "FD24 E-2", mode: ThashMode::Sha2Simple, budget: "2^30",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 32, d: 4, fors_height: 10, fors_trees: 15, w: 32 }) },
        Row { name: "FD24 E-6", mode: ThashMode::Sha2Simple, budget: "2^30",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 32, d: 4, fors_height: 13, fors_trees: 11, w: 16 }) },
        // Fluhrer-Dang Tables 10 and 11: category 1 at 2^40 signatures per key.
        Row { name: "FD24 H-1 (2^40)", mode: ThashMode::Sha2Simple, budget: "2^40",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 42, d: 7, fors_height: 13, fors_trees: 11, w: 64 }) },
        Row { name: "FD24 H-5 (2^40)", mode: ThashMode::Sha2Simple, budget: "2^40",
              scheme: Scheme::Plain(Params::fd24_h5()) },
        Row { name: "FD24 I-2 (2^40)", mode: ThashMode::Sha2Simple, budget: "2^40",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 45, d: 5, fors_height: 16, fors_trees: 8, w: 128 }) },
        Row { name: "FD24 I-6 (2^40)", mode: ThashMode::Sha2Simple, budget: "2^40",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 50, d: 5, fors_height: 15, fors_trees: 8, w: 64 }) },
        Row { name: "FD24 I-12 (2^40)", mode: ThashMode::Sha2Simple, budget: "2^40",
              scheme: Scheme::Plain(Params::fd24_i12()) },
        // Fluhrer-Dang S-2 (Table 22): the level-3 2^30 pick with cheap
        // verification (d = 2, w = 16) and 156x overuse safety, under a
        // 10^8-hash signing bound. n = 24, so SHAKE (the SHA-2 port is
        // level-1 only).
        Row { name: "FD24 S-2 (level 3)", mode: ThashMode::ShakeSimple, budget: "2^30",
              scheme: Scheme::Plain(Params {
                  n: 24, full_height: 30, d: 2, fors_height: 18, fors_trees: 12, w: 16 }) },
        // Fluhrer-Dang R-5 / R-6 (Table 21): level-3 2^30 picks under the
        // 10^7-hash signing bound (seconds, not half-minutes): d = 3, w = 16.
        Row { name: "FD24 R-5 (level 3)", mode: ThashMode::ShakeSimple, budget: "2^30",
              scheme: Scheme::Plain(Params {
                  n: 24, full_height: 33, d: 3, fors_height: 17, fors_trees: 12, w: 16 }) },
        Row { name: "FD24 R-6 (level 3)", mode: ThashMode::ShakeSimple, budget: "2^30",
              scheme: Scheme::Plain(Params {
                  n: 24, full_height: 33, d: 3, fors_height: 16, fors_trees: 14, w: 16 }) },
        // Fluhrer-Dang 2^10 sets (Tables 37-38), the KES-leaf candidates of
        // pq-kes: uncached reference flow here; pq-kes measures the cached
        // signer.
        Row { name: "FD24 bb-6 (KES leaf)", mode: ThashMode::Sha2Simple, budget: "2^10",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 9, d: 1, fors_height: 14, fors_trees: 11, w: 16 }) },
        Row { name: "FD24 bb-18 (KES leaf)", mode: ThashMode::Sha2Simple, budget: "2^10",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 16, d: 2, fors_height: 13, fors_trees: 10, w: 16 }) },
        Row { name: "FD24 cc-9 (KES leaf)", mode: ThashMode::Sha2Simple, budget: "2^10",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 12, d: 1, fors_height: 15, fors_trees: 9, w: 16 }) },
        Row { name: "FD24 aa-1 (KES leaf)", mode: ThashMode::Sha2Simple, budget: "2^10",
              scheme: Scheme::Plain(Params {
                  n: 16, full_height: 12, d: 2, fors_height: 9, fors_trees: 17, w: 16 }) },
        // Fluhrer-Dang N-7 (Table 16): level-3 2^20 pick under the 10^6-hash
        // signing bound: d = 3, w = 16, sub-second signing, 364x overuse.
        Row { name: "FD24 N-7 (level 3)", mode: ThashMode::ShakeSimple, budget: "2^20",
              scheme: Scheme::Plain(Params {
                  n: 24, full_height: 24, d: 3, fors_height: 12, fors_trees: 18, w: 16 }) },
        Row { name: "SPHINCS+C-128s (Table 2)", mode: ThashMode::ShakeRobust, budget: "2^64",
              scheme: Scheme::C(ParamsC::shake_128s()) },
        Row { name: "SPHINCS+C-128f (Table 2)", mode: ThashMode::ShakeRobust, budget: "2^64",
              scheme: Scheme::C(ParamsC::shake_128f()) },
        Row { name: "W+C+PORS+FP 128s2 (Table 6)", mode: ThashMode::ShakeRobust, budget: "2^64",
              scheme: Scheme::Fp(ParamsFp::shake_128s2()) },
        // Reduced signing budgets (KN25 Tables 1-2), SHA-256-simple: the
        // Cardano-relevant instantiation.
        Row { name: "KN25 W+C+P+FP h32d4 w256", mode: ThashMode::Sha2Simple, budget: "2^30",
              scheme: Scheme::Fp(kn25_fp(32, 4, 14, 10, 256, 106)) },
        Row { name: "KN25 W+C+P+FP h20d2 w256", mode: ThashMode::Sha2Simple, budget: "2^20",
              scheme: Scheme::Fp(kn25_fp(20, 2, 15, 10, 256, 114)) },
        Row { name: "KN25 W+C+P+FP h24d2 w16 (cheap verify)", mode: ThashMode::Sha2Simple, budget: "2^20",
              scheme: Scheme::Fp(kn25_fp(24, 2, 16, 8, 16, 97)) },
        Row { name: "KN25 W+C+F+C h24d2 w16", mode: ThashMode::Sha2Simple, budget: "2^20",
              scheme: Scheme::C(ParamsC {
                  base: Params { n: 16, full_height: 24, d: 2, fors_height: 16, fors_trees: 7, w: 16 },
                  wots_zero_bits: 0,
                  fors_zero_last_bits: 16,
              }) },
    ];

    println!("| set | hash | budget | sig B | keygen ms | sign ms (med) | verify ms | kg hashes | sign hashes (med) | vf hashes | FTS grinds | WOTS grinds (sum) |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    for row in &rows {
        if let Some(f) = &only {
            if !row.name.contains(f.as_str()) {
                continue;
            }
        }
        let m = bench_row(row, sign_iters, verify_iters);
        let med_sign = median(&m.sign_ms);
        let mut sh = m.sign_hashes.clone();
        sh.sort_unstable();
        let med_sign_h = sh[sh.len() / 2];
        let gf = if m.grind_fts.is_empty() {
            "-".into()
        } else {
            let max = m.grind_fts.iter().max().unwrap();
            let mean = m.grind_fts.iter().sum::<u64>() / m.grind_fts.len() as u64;
            format!("{mean} (max {max})")
        };
        let gw = if m.grind_wots.is_empty() {
            "-".into()
        } else {
            let max = m.grind_wots.iter().max().unwrap();
            let mean = m.grind_wots.iter().sum::<u64>() / m.grind_wots.len() as u64;
            format!("{mean} (max {max})")
        };
        println!(
            "| {} | {} | {} | {} | {:.1} | {:.1} | {:.3} | {} | {} | {} | {} | {} |",
            row.name,
            mode_name(row.mode),
            row.budget,
            m.sig_bytes,
            m.kg_ms,
            med_sign,
            m.verify_ms,
            m.kg_hashes,
            med_sign_h,
            m.verify_hashes,
            gf,
            gw,
        );
    }
}
