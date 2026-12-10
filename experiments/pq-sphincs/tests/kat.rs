//! Known-answer tests against the SPHINCS+ reference and the SPHINCS+C authors' fork.
//!
//! Replays the NIST KAT flow (PQCgenKAT_sign.c + rng.c) and compares every
//! byte of pk, sk and signature against the reference .rsp files in tests/fixtures/.
//!
//! By default only the first 3 counts run (~10 s). Set PQ_SPHINCS_KAT_ALL=1
//! for all 100 cases per file. Override the fixture directory with PQ_SPHINCS_KAT_DIR.

use std::path::PathBuf;

use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes256;

use pq_sphincs::{
    seed_keypair, seed_keypair_c, sign_detached, sign_detached_c, verify_detached,
    verify_detached_c, Params, ParamsC, ThashMode,
};

/// AES-256-CTR DRBG from NIST's rng.c.
struct NistDrbg {
    key: [u8; 32],
    v: [u8; 16],
}

fn aes256_ecb(key: &[u8; 32], block: &[u8; 16]) -> [u8; 16] {
    let cipher = Aes256::new(key.into());
    let mut b = (*block).into();
    cipher.encrypt_block(&mut b);
    b.into()
}

fn increment(v: &mut [u8; 16]) {
    for j in (0..16).rev() {
        if v[j] == 0xff {
            v[j] = 0x00;
        } else {
            v[j] += 1;
            break;
        }
    }
}

impl NistDrbg {
    fn new(entropy: &[u8; 48]) -> Self {
        let mut d = NistDrbg { key: [0u8; 32], v: [0u8; 16] };
        d.update(Some(entropy));
        d
    }

    fn update(&mut self, provided: Option<&[u8; 48]>) {
        let mut temp = [0u8; 48];
        for i in 0..3 {
            increment(&mut self.v);
            temp[16 * i..16 * (i + 1)].copy_from_slice(&aes256_ecb(&self.key, &self.v));
        }
        if let Some(p) = provided {
            for i in 0..48 {
                temp[i] ^= p[i];
            }
        }
        self.key.copy_from_slice(&temp[..32]);
        self.v.copy_from_slice(&temp[32..]);
    }

    fn fill(&mut self, out: &mut [u8]) {
        let mut i = 0;
        let mut remaining = out.len();
        while remaining > 0 {
            increment(&mut self.v);
            let block = aes256_ecb(&self.key, &self.v);
            let take = remaining.min(16);
            out[i..i + take].copy_from_slice(&block[..take]);
            i += take;
            remaining -= take;
        }
        self.update(None);
    }
}

struct KatEntry {
    count: usize,
    seed: [u8; 48],
    msg: Vec<u8>,
    pk: Vec<u8>,
    sk: Vec<u8>,
    sm: Vec<u8>,
}

fn parse_rsp(text: &str) -> Vec<KatEntry> {
    let mut entries = Vec::new();
    let mut count = None;
    let mut seed = None;
    let mut msg = None;
    let mut pk = None;
    let mut sk = None;

    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("count = ") {
            count = Some(v.parse::<usize>().unwrap());
        } else if let Some(v) = line.strip_prefix("seed = ") {
            let bytes = hex::decode(v).unwrap();
            seed = Some(<[u8; 48]>::try_from(bytes.as_slice()).unwrap());
        } else if let Some(v) = line.strip_prefix("msg = ") {
            msg = Some(hex::decode(v).unwrap());
        } else if let Some(v) = line.strip_prefix("pk = ") {
            pk = Some(hex::decode(v).unwrap());
        } else if let Some(v) = line.strip_prefix("sk = ") {
            sk = Some(hex::decode(v).unwrap());
        } else if let Some(v) = line.strip_prefix("sm = ") {
            entries.push(KatEntry {
                count: count.take().unwrap(),
                seed: seed.take().unwrap(),
                msg: msg.take().unwrap(),
                pk: pk.take().unwrap(),
                sk: sk.take().unwrap(),
                sm: hex::decode(v).unwrap(),
            });
        }
    }
    entries
}

#[test]
fn kat_shake_128s_robust() {
    run_kat("sphincsplus-shake-128s-robust.rsp", Params::shake_128s(), ThashMode::ShakeRobust);
}

#[test]
fn kat_sha2_128s_simple() {
    run_kat("sphincsplus-sha2-128s-simple.rsp", Params::shake_128s(), ThashMode::Sha2Simple);
}

/// SPHINCS+C KATs against the authors' fork (eyalr0/sphincsplusc).
/// 128s: the compressed Table 2 set (w=128, 2 zero bits), 6304 bytes.
#[test]
fn kat_spc_shake_128s_robust() {
    run_kat_c("sphincsplusc-shake-128s-robust.rsp", ParamsC::shake_128s());
}

/// 128f: w=16, no partial digit, t'=2^8; 14904 bytes. Covers the w=16
/// digit path and the zero_bits=0 edge of the grind condition.
#[test]
fn kat_spc_shake_128f_robust() {
    run_kat_c("sphincsplusc-shake-128f-robust.rsp", ParamsC::shake_128f());
}

fn run_kat_c(file: &str, pc: ParamsC) {
    let entries = load_entries(file);
    let limit = if std::env::var("PQ_SPHINCS_KAT_ALL").is_ok() { 100 } else { 3 };
    let mode = ThashMode::ShakeRobust;

    for entry in &entries[..limit] {
        let mut drbg = NistDrbg::new(&entry.seed);

        let mut kp_seed = vec![0u8; pc.seed_bytes()];
        drbg.fill(&mut kp_seed);
        let (pk, sk) = seed_keypair_c(&pc, mode, &kp_seed);
        assert_eq!(pk, entry.pk, "pk mismatch at count {}", entry.count);
        assert_eq!(sk, entry.sk, "sk mismatch at count {}", entry.count);

        let mut optrand = vec![0u8; pc.base.n];
        drbg.fill(&mut optrand);
        let sig = sign_detached_c(&pc, mode, &sk, &entry.msg, &optrand).unwrap();

        let mut sm = sig.clone();
        sm.extend_from_slice(&entry.msg);
        assert_eq!(sm, entry.sm, "signature mismatch at count {}", entry.count);

        assert!(verify_detached_c(&pc, mode, &sig, &entry.msg, &pk));
    }
    eprintln!("SPHINCS+C KAT: {limit}/100 counts verified byte-for-byte");
}

fn load_entries(file: &str) -> Vec<KatEntry> {
    let dir = std::env::var_os("PQ_SPHINCS_KAT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"));
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read KAT fixture {}: {e} (see PARAMETERS.md)", path.display()));
    let entries = parse_rsp(&text);
    assert_eq!(entries.len(), 100, "expected 100 KAT entries");
    entries
}

fn run_kat(file: &str, p: Params, mode: ThashMode) {
    let entries = load_entries(file);
    let limit = if std::env::var("PQ_SPHINCS_KAT_ALL").is_ok() { 100 } else { 3 };

    for entry in &entries[..limit] {
        // Per-count DRBG, exactly as PQCgenKAT_sign.c: keypair consumes 48
        // bytes (3n seed), signing consumes n bytes (optrand).
        let mut drbg = NistDrbg::new(&entry.seed);

        let mut kp_seed = vec![0u8; p.seed_bytes()];
        drbg.fill(&mut kp_seed);
        let (pk, sk) = seed_keypair(&p, mode, &kp_seed);
        assert_eq!(pk, entry.pk, "pk mismatch at count {}", entry.count);
        assert_eq!(sk, entry.sk, "sk mismatch at count {}", entry.count);

        let mut optrand = vec![0u8; p.n];
        drbg.fill(&mut optrand);
        let sig = sign_detached(&p, mode, &sk, &entry.msg, &optrand);

        let mut sm = sig.clone();
        sm.extend_from_slice(&entry.msg);
        assert_eq!(sm, entry.sm, "signature mismatch at count {}", entry.count);

        assert!(verify_detached(&p, mode, &sig, &entry.msg, &pk));
    }
    eprintln!("KAT: {limit}/100 counts verified byte-for-byte");
}
