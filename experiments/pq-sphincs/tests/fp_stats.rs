//! Statistical validation of PORS+FP against the authors' analytical
//! Octopus PMF (octopus_pmf.py in github.com/MehdiAbri/PORS-FP; also
//! vendored in BlockstreamResearch/SPHINCS-Parameters).
//!
//! No PORS+FP reference implementation exists, so instead of KATs we check
//! that the distribution of |Octopus(I)| — I sampled by our H2
//! hash-to-subset over counter trials, exactly as the signer grinds —
//! matches the exact PMF the security analysis is computed from. This
//! validates the subset sampler (uniform k-subsets), the left-filled tree
//! shape, and the Octopus merge in one measurement.
//!
//! Analytical constants below were produced by:
//!   pmf_leftfilled(14*2**12, 14): P(M <= 135) = 3.655381e-04,
//!     mean = 156.294
//!   pmf_leftfilled(48, 6): mean = 14.679068, P(M <= 24) = 1.0

use pq_sphincs::hash::Ctx;
use pq_sphincs::pors::{fp_sample, octopus_auth_labels};
use pq_sphincs::{Params, ParamsC, ParamsFp, ThashMode};

fn fp_with(t: u32, k: u32, m_max: u32) -> ParamsFp {
    ParamsFp {
        pc: ParamsC {
            base: Params { n: 16, full_height: 66, d: 11, fors_height: 0, fors_trees: 0, w: 128 },
            wots_zero_bits: 2,
            fors_zero_last_bits: 0,
        },
        t,
        k,
        m_max,
    }
}

fn sample_sizes(fp: &ParamsFp, trials: u32) -> Vec<usize> {
    let ctx = Ctx {
        params: &fp.pc.base,
        mode: ThashMode::ShakeSimple,
        pub_seed: vec![0x42; 16],
        sk_seed: Vec::new(),
    };
    let r = vec![0x24; 16];
    let pk = vec![0x18; 32];
    (0..trials)
        .map(|c| octopus_auth_labels(fp, &fp_sample(&ctx, fp, &r, &pk, b"stats", c).subset).len())
        .collect()
}

/// Tiny left-filled tree (t = 48): the empirical size distribution must
/// match the exact PMF closely — this pins the tree shape and the merge.
#[test]
fn fp_octopus_pmf_tiny() {
    let fp = fp_with(48, 6, 24);
    let trials = 200_000u32;
    let sizes = sample_sizes(&fp, trials);

    let mean: f64 = sizes.iter().map(|&s| s as f64).sum::<f64>() / trials as f64;
    let expected_mean = 14.679068;
    assert!(
        (mean - expected_mean).abs() < 0.05,
        "mean |Octopus| = {mean:.4}, analytical {expected_mean}"
    );

    // Support must stay within the analytical support [3, 18] for t=48,k=6.
    let max = *sizes.iter().max().unwrap();
    let min = *sizes.iter().min().unwrap();
    assert!(min >= 3 && max <= 18, "size out of analytical support: [{min}, {max}]");

    // Spot-check the two largest-probability bins (exact 0.226971 at 15,
    // 0.176236 at 16): 200k trials give ~0.3% absolute accuracy.
    for (bin, p_exact) in [(15usize, 0.226971), (16usize, 0.176236)] {
        let p_emp = sizes.iter().filter(|&&s| s == bin).count() as f64 / trials as f64;
        assert!(
            (p_emp - p_exact).abs() < 0.01,
            "P(M = {bin}) empirical {p_emp:.4} vs exact {p_exact}"
        );
    }
}

/// Full-size end-to-end: one signature at the real 128s2 combination
/// (t = 2^17, tau ~ 1.13e-5, so ~88k grind trials expected; a few seconds).
/// Run explicitly: cargo test --test fp_stats fp_full_size -- --ignored
#[test]
#[ignore]
fn fp_full_size_128s2_roundtrip() {
    use pq_sphincs::{seed_keypair_fp, sign_detached_fp, verify_detached_fp};
    let fp = ParamsFp::shake_128s2();
    let mode = ThashMode::ShakeRobust;
    let seed: Vec<u8> = (0..fp.seed_bytes() as u8).collect();
    let optrand = vec![7u8; fp.pc.base.n];
    let (pk, sk) = seed_keypair_fp(&fp, mode, &seed);
    let sig = sign_detached_fp(&fp, mode, &sk, b"full size", &optrand).unwrap();
    assert_eq!(sig.len(), 6096);
    assert!(verify_detached_fp(&fp, mode, &sig, b"full size", &pk));
    assert!(!verify_detached_fp(&fp, mode, &sig, b"tampered", &pk));
    eprintln!("128s2 end-to-end: 6096-byte signature signed and verified");
}

/// Paper 128s1 geometry (t = 14*2^12, k = 14, m_max = 135): the measured
/// grind acceptance rate must match tau = 3.655381e-04 (the paper quotes
/// 3.66e-4) and the mean must match 156.294.
#[test]
fn fp_octopus_tau_128s1() {
    let fp = fp_with(14 * (1 << 12), 14, 135);
    let trials = 500_000u32;
    let sizes = sample_sizes(&fp, trials);

    let mean: f64 = sizes.iter().map(|&s| s as f64).sum::<f64>() / trials as f64;
    assert!((mean - 156.294).abs() < 0.2, "mean |Octopus| = {mean:.3}, analytical 156.294");

    let tau_exact = 3.655381e-4;
    let hits = sizes.iter().filter(|&&s| s <= 135).count() as f64;
    let tau_emp = hits / trials as f64;
    // ~183 expected hits; +/-40% is > 5 sigma, so flakes are negligible
    // while real bugs (wrong tree shape, biased sampler) still fail.
    assert!(
        tau_emp > tau_exact * 0.6 && tau_emp < tau_exact * 1.4,
        "tau empirical {tau_emp:.3e} ({hits} hits) vs analytical {tau_exact:.3e}"
    );
    eprintln!(
        "128s1: tau = {tau_emp:.3e} (analytical 3.655e-4), mean = {mean:.3} (analytical 156.294)"
    );
}
